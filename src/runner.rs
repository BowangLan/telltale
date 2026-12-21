//! Shell execution independent of GPUI. The owner cancels a run by dropping its task.

use std::{process::Stdio, time::Duration};

use smol::{
    Timer, future,
    io::{self, AsyncBufReadExt, AsyncReadExt, BufReader},
    process::Command,
    stream::StreamExt,
};

pub type Reading = Result<String, String>;

/// A stream or zero-interval command runs once. Polls retry even after a failure.
pub async fn run(command: &str, interval: f32, stream: bool, mut publish: impl FnMut(Reading)) {
    loop {
        if let Err(error) = execute(command, stream, &mut publish).await {
            publish(Err(error.to_string()));
        }
        if stream || interval <= 0.0 {
            break;
        }
        Timer::after(Duration::from_secs_f32(interval.max(0.1))).await;
    }
}

async fn execute(command: &str, stream: bool, publish: &mut impl FnMut(Reading)) -> io::Result<()> {
    let mut child = Command::new("/bin/sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();

    // Drain both pipes concurrently, retaining only a bounded diagnostic on long runs.
    let diagnostics = async {
        let mut prefix = Vec::new();
        (&mut stderr).take(4096).read_to_end(&mut prefix).await?;
        io::copy(stderr, &mut io::sink()).await?;
        Ok::<_, io::Error>(prefix)
    };
    let output = async {
        if stream {
            let mut lines = BufReader::new(stdout).lines();
            let mut empty = true;
            while let Some(line) = lines.next().await {
                publish(Ok(line?));
                empty = false;
                // Let other tasks run even when stdout is continuously readable.
                future::yield_now().await;
            }
            // A successful empty stream should leave the loading state too.
            Ok(empty.then(String::new))
        } else {
            let mut bytes = Vec::new();
            stdout.read_to_end(&mut bytes).await?;
            Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
        }
    };
    let (pending, stderr) = future::try_zip(output, diagnostics).await?;
    let status = child.status().await?;
    if !status.success() {
        let diagnostic = String::from_utf8_lossy(&stderr);
        let detail = diagnostic.trim().lines().next().unwrap_or_default();
        return Err(io::Error::other(if detail.is_empty() {
            status.to_string()
        } else {
            format!("{status}: {detail}")
        }));
    }
    if let Some(reading) = pending {
        publish(Ok(reading));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(command: &str, stream: bool) -> Vec<Reading> {
        let mut readings = Vec::new();
        smol::block_on(run(command, 0.0, stream, |r| readings.push(r)));
        readings
    }

    #[test]
    fn polling_keeps_multiline_output_together() {
        assert_eq!(collect("printf 'a\\nb'", false), [Ok("a\nb".into())]);
    }

    #[test]
    fn stdout_does_not_mask_failure() {
        let readings = collect("echo 42; echo broken >&2; exit 7", false);
        assert_eq!(readings.len(), 1);
        let error = readings[0].as_ref().unwrap_err();
        assert!(error.contains("broken") && error.contains('7'));
    }

    #[test]
    fn successful_eof_preserves_the_last_reading() {
        assert_eq!(
            collect("printf '1\\n2'", true),
            [Ok("1".into()), Ok("2".into())]
        );
        assert_eq!(collect("true", true), [Ok(String::new())]);
    }

    #[test]
    fn stream_drains_stderr_and_reports_exit_after_readings() {
        let events = collect(
            "echo broken >&2; head -c 200000 /dev/zero >&2; echo 1; exit 3",
            true,
        );
        assert_eq!(events.len(), 2);
        assert_eq!(events[0], Ok("1".into()));
        assert!(events[1].as_ref().unwrap_err().contains("broken"));
    }
}
