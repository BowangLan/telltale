//! Opt-in, local job reports. Each wrapper owns one file and keeps only its
//! most recent status. A project viewer reads an explicit list of those files.
use crate::{
    config::{Format, View},
    live::{self, Event, Spec},
};
use std::{
    fs::File,
    io::{self, Read, Seek, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

pub fn create(path: &Path) -> Result<File, String> {
    File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Report {
    summary: String,
    finished: bool,
}

pub fn publish(file: &mut File, text: &str, finished: bool) -> io::Result<()> {
    let bytes = serde_json::to_vec(&Report {
        summary: text.into(),
        finished,
    })?;
    file.lock()?;
    let result = (|| {
        file.rewind()?;
        file.write_all(&bytes)?;
        file.set_len(bytes.len() as u64)
    })();
    file.unlock()?;
    result
}

fn read(path: &Path) -> Option<(Report, Duration)> {
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let file = File::open(path).ok()?;
    file.try_lock_shared().ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > 8192 {
        return None;
    }
    let age = meta.modified().ok()?.elapsed().unwrap_or_default();
    let report = serde_json::from_reader(file.take(8193)).ok()?;
    Some((report, age))
}

struct Job {
    name: String,
    path: PathBuf,
    last: Option<String>,
}

impl Job {
    fn line(&mut self) -> String {
        if let Some((report, age)) = read(&self.path) {
            let summary = report
                .summary
                .lines()
                .take(6)
                .map(|s| {
                    s.chars()
                        .filter(|c| !c.is_control())
                        .take(96)
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n    ");
            self.last = Some(summary.clone());
            let stale = !report.finished && age >= Duration::from_secs(5);
            let state = if stale {
                "No heartbeat · last report · "
            } else {
                ""
            };
            format!("{}   {state}{summary}", self.name)
        } else {
            match &self.last {
                Some(last) => format!("{}   Report unavailable · last report · {last}", self.name),
                None => format!("{}   Waiting for report", self.name),
            }
        }
    }
}

fn parse(args: &[String]) -> Result<(String, Vec<Job>), String> {
    let mut project = None;
    let mut jobs: Vec<Job> = vec![];
    for pair in args.chunks(2) {
        let [flag, value] = pair else {
            return Err("missing jobs option value".into());
        };
        match flag.as_str() {
            "--project" if project.is_none() => project = Some(value.clone()),
            "--job" => {
                let (name, path) = value.split_once('=').ok_or("use --job NAME=FILE")?;
                if name.trim().is_empty()
                    || name.len() > 32
                    || name.contains(char::is_control)
                    || path.is_empty()
                    || jobs
                        .iter()
                        .any(|j| j.name == name || j.path == Path::new(path))
                {
                    return Err("use distinct job names (up to 32 bytes) and report files".into());
                }
                jobs.push(Job {
                    name: name.into(),
                    path: path.into(),
                    last: None,
                });
            }
            _ => return Err(format!("unexpected option {flag}")),
        }
    }
    if !(1..=16).contains(&jobs.len()) {
        return Err("use 1–16 jobs".into());
    }
    Ok((project.ok_or("provide --project NAME")?, jobs))
}

pub fn watch(args: &[String]) -> Result<(), String> {
    let (project, mut jobs) = parse(args)?;
    let mut spec = Spec::new(View::Text);
    spec.title = project;
    spec.width = 580.;
    spec.height = (110. + jobs.len() as f32 * 118.).min(680.);
    spec.format = Format::Jsonl;
    spec.field = Some("jobs".into());
    spec.validate()?;
    let (tx, rx) = smol::channel::bounded(1);
    std::thread::spawn(move || {
        loop {
            let summary = jobs
                .iter_mut()
                .map(Job::line)
                .collect::<Vec<_>>()
                .join("\n\n");
            let line = serde_json::json!({"jobs":summary}).to_string();
            if tx.send_blocking(Event::Data(Ok(line))).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    live::start(spec, rx);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_jobs_keep_their_last_status_on_disconnect() {
        let base = std::env::temp_dir().join(format!("jobs-{}", std::process::id()));
        let other = base.with_extension("two");
        let args = [
            "--project".into(),
            "demo".into(),
            "--job".into(),
            format!("one={}", base.display()),
            "--job".into(),
            format!("two={}", other.display()),
        ];
        let (_, mut jobs) = parse(&args).unwrap();
        assert!(jobs[0].line().contains("Waiting"));
        let mut a = create(&base).unwrap();
        let mut b = create(&other).unwrap();
        publish(&mut a, "Running", false).unwrap();
        publish(&mut b, "Running", false).unwrap();
        assert_eq!(jobs[0].line(), "one   Running");
        a.set_modified(std::time::SystemTime::now() - Duration::from_secs(10))
            .unwrap();
        assert!(jobs[0].line().contains("No heartbeat"));
        std::fs::remove_file(base).unwrap();
        assert!(jobs[0].line().contains("unavailable"));
        publish(&mut b, "Failed (7)", true).unwrap();
        assert_eq!(jobs[1].line(), "two   Failed (7)");
        std::fs::remove_file(other).unwrap();
        let mut duplicate = args.clone();
        duplicate[5] = args[3].clone();
        assert!(parse(&duplicate).is_err());
    }
}
