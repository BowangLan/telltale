//! Supervise the actual program. The separate viewer is expendable and never
//! inherits the job's input or redirects its output.
use serde::Deserialize;
use std::{
    io::{Read, Write},
    os::unix::process::ExitStatusExt,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

struct Options<'a> {
    title: String,
    args: &'a [String],
    progress: Option<PathBuf>,
    report: Option<PathBuf>,
    quiet: Duration,
    notify: bool,
}

fn parse(args: &[String]) -> Result<Options<'_>, String> {
    let split = args
        .iter()
        .position(|a| a == "--")
        .ok_or("usage: telltale run [options] -- PROGRAM [ARGS]")?;
    let (flags, cmd) = args.split_at(split);
    let args = &cmd[1..];
    let exe = args.first().ok_or("missing program after --")?;
    let mut title = Path::new(exe)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut project = None;
    let mut progress = None;
    let mut report = None;
    let mut quiet = Duration::from_secs(60);
    let mut notify = false;
    let mut it = flags.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("missing value for {flag}"));
        match flag.as_str() {
            "--title" => title = value()?.clone(),
            "--project" => project = Some(value()?),
            "--report" if report.is_none() => report = Some(PathBuf::from(value()?)),
            "--progress" => progress = Some(PathBuf::from(value()?)),
            "--quiet-after" => quiet = crate::cli::duration(value()?)?,
            "--notify" => notify = true,
            _ => return Err(format!("unknown job flag {flag}")),
        }
    }
    if let Some(project) = project {
        title = format!("{project} / {title}")
    }
    if title.trim().is_empty() || title.len() > 256 {
        return Err("use a short nonempty title".into());
    }
    Ok(Options {
        title,
        args,
        progress,
        report,
        quiet,
        notify,
    })
}

#[derive(Deserialize, Debug, PartialEq, Clone, Copy)]
struct Progress {
    completed: u64,
    total: Option<u64>,
    #[serde(default)]
    retries: u64,
}

fn snapshot(path: &Path) -> Option<Progress> {
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > 8192 {
        return None;
    }
    let reader = std::fs::File::open(path).ok()?.take(8193);
    serde_json::from_reader(reader).ok()
}

#[derive(Default)]
struct Tracker {
    last: Option<Progress>,
    changed: Duration,
    rate: Option<f64>,
    quiet: bool,
}
impl Tracker {
    fn observe(&mut self, now: Duration, next: Option<Progress>, threshold: Duration) -> String {
        if let Some(p) = next
            && self.last.map(|v| v.completed) != Some(p.completed)
        {
            let secs = now.saturating_sub(self.changed).as_secs_f64();
            self.rate = self
                .last
                .filter(|last| p.completed > last.completed && secs > 0.)
                .map(|last| (p.completed - last.completed) as f64 / secs);
            self.changed = now;
        }
        if next.is_some() {
            self.last = next
        }
        let age = now.saturating_sub(self.changed);
        self.quiet = age >= threshold;
        let Some(p) = self.last else {
            return format!("Waiting for progress · {}s", now.as_secs());
        };
        let total = p.total.map(|t| format!(" / {t}")).unwrap_or_default();
        let mut message = format!(
            "Completed   {}{total}\nRetries     {}\nLast change {}s ago",
            p.completed,
            p.retries,
            age.as_secs()
        );
        if next.is_none() {
            message.push_str("\nProgress unavailable");
        } else if self.quiet {
            message.push_str("\nNo recent progress");
        } else if let Some(rate) = self.rate {
            message.push_str(&format!("\nRate        {rate:.1}/s"));
            if let Some(t) = p.total
                && t > p.completed
            {
                message.push_str(&format!("   ETA ~{:.0}s", (t - p.completed) as f64 / rate));
            }
        }
        message
    }
}

fn status_code(s: ExitStatus) -> i32 {
    s.code().unwrap_or_else(|| 128 + s.signal().unwrap_or(1))
}

#[cfg(target_os = "macos")]
fn notify(title: &str, message: &str) {
    // Values are argv, never part of the AppleScript source.
    let _ = Command::new("/usr/bin/osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "display notification (item 2 of argv) with title (item 1 of argv)",
            "-e",
            "end run",
            "--",
            title,
            message,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
#[cfg(not(target_os = "macos"))]
fn notify(_title: &str, _message: &str) {}

pub fn run(args: &[String]) -> Result<i32, String> {
    let opts = parse(args)?;
    if opts.report.is_some() && opts.report == opts.progress {
        return Err("use different files for --progress and --report".into());
    }
    let mut report = opts
        .report
        .as_deref()
        .map(crate::project::create)
        .transpose()?;
    let previous = opts.progress.as_deref().and_then(snapshot);
    let mut fresh = previous.is_none();
    let mut job = Command::new(&opts.args[0])
        .args(&opts.args[1..])
        .spawn()
        .map_err(|e| {
            if let Some(file) = &mut report {
                let _ = crate::project::publish(file, "Failed to start", true);
            }
            format!("{}: {e}", opts.args[0])
        })?;
    let start = Instant::now();
    let viewer = if report.is_some() {
        None
    } else {
        std::env::current_exe()
            .and_then(|exe| {
                Command::new(exe)
                    .args([
                        "text",
                        "--format",
                        "jsonl",
                        "--field",
                        "summary",
                        "--title",
                        &opts.title,
                        "--height",
                        "200",
                        "--close-after",
                        "4s",
                    ])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
            })
            .ok()
    };
    let mut pipe = viewer.and_then(|mut viewer| {
        let pipe = viewer.stdin.take();
        std::thread::spawn(move || {
            let _ = viewer.wait();
        });
        pipe
    });
    // Like system(3): a terminal Ctrl-C or Ctrl-\ reaches the job directly,
    // so outlive it and report whatever status it chooses.
    unsafe extern "C" {
        fn signal(sig: i32, handler: usize) -> usize;
    }
    const SIG_IGN: usize = 1;
    unsafe {
        signal(2, SIG_IGN); // SIGINT
        signal(3, SIG_IGN); // SIGQUIT
    }
    let mut tracker = Tracker::default();
    loop {
        let status = job.try_wait().map_err(|e| e.to_string())?;
        let elapsed = start.elapsed();
        let mut text = format!(
            "{}   {}s   PID {}",
            match status {
                Some(s) if s.success() => "Succeeded".into(),
                Some(s) => format!("Failed ({})", status_code(s)),
                None => String::from("Running"),
            },
            elapsed.as_secs(),
            job.id()
        );
        if let Some(path) = &opts.progress {
            let next = snapshot(path);
            fresh |= next.is_some() && next != previous;
            let was_quiet = tracker.quiet;
            let details = tracker.observe(elapsed, if fresh { next } else { None }, opts.quiet);
            text.push_str(&format!("\n{details}"));
            if opts.notify && status.is_none() && !was_quiet && tracker.quiet {
                notify(&opts.title, "No recent progress");
            }
        }
        if let Some(file) = &mut report
            && let Err(e) = crate::project::publish(file, &text, status.is_some())
        {
            eprintln!("telltale: could not write job report: {e}");
            report = None;
        }
        if let Some(out) = &mut pipe
            && writeln!(out, "{}", serde_json::json!({"summary":text})).is_err()
        {
            pipe = None;
        }
        if let Some(status) = status {
            if opts.notify {
                notify(
                    &opts.title,
                    if status.success() {
                        "Job succeeded"
                    } else {
                        "Job failed"
                    },
                )
            }
            return Ok(status_code(status));
        }
        // Keep fast commands responsive without repainting constantly.
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(50));
            if job.try_wait().map_err(|e| e.to_string())?.is_some() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_estimates_after_progress_and_suppresses_stale_estimates() {
        let mut t = Tracker::default();
        let mut step = |s, n| {
            t.observe(
                Duration::from_secs(s),
                Some(Progress {
                    completed: n,
                    total: Some(30),
                    retries: 1,
                }),
                Duration::from_secs(4),
            )
        };
        assert!(!step(1, 10).contains("ETA"));
        assert!(step(3, 20).contains("ETA ~2s"));
        assert!(step(7, 20).contains("No recent progress"));
        assert!(!step(8, 1).contains("ETA"));
    }
}
