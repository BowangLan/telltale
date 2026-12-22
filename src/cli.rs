//! Parse requests before loading the persistent dashboard or opening any windows.

use crate::{
    config::{Format, View},
    live::{self, Event, Spec},
};
use smol::channel::Sender;
use std::{
    io::{self, BufRead, Read},
    time::Duration,
};

const HELP: &str = "telltale                         Open your saved dashboard
telltale templates                List built-in panels and inputs
telltale template show|run NAME [VALUE]   Print TOML or open a temporary panel
telltale jobs --project NAME --job LABEL=FILE [--job LABEL=FILE ...]
telltale run [--report FILE] [--title NAME] [--project NAME] [--progress FILE] [--quiet-after 60s] [--notify] -- PROGRAM [ARGS]
telltale serve [--stdio]         Start a local server or a private child session
telltale publish                 Relay JSON Lines in one session
telltale layout FILE [options]   Reuse a layout on new input
telltale bind FILE SOURCE        Print a dashboard panel as TOML
telltale chart|text|bar|ring|gauge|rows|table [options]
  --theme dark|light|system  --save-layout FILE
  --title NAME  --width PX  --height PX  --close-after 10s
  --format jsonl --field KEY     Select one field per input object
  --samples N                    Chart history or text tail length
  --unit TEXT  --max NUMBER      Numeric caption and scale

Pipe one reading per line. Closing the window closes this end of the pipe.
By default the viewer stays in the foreground after input ends.";

pub fn dispatch(args: &[String]) -> Result<(), String> {
    match args[0].as_str() {
        "templates" | "template" => return crate::templates::dispatch(args),
        "bind" => {
            let [_, path, source] = args else {
                return Err("usage: telltale bind FILE SOURCE".into());
            };
            print!(
                "{}",
                crate::layout::bind(&crate::layout::load(path)?, source)?
            );
            return Ok(());
        }
        "jobs" => return crate::project::watch(&args[1..]),
        "run" => std::process::exit(crate::job::run(&args[1..])?),
        "serve" if args.get(1).is_some_and(|v| v == "--stdio") && args.len() == 2 => {
            crate::publish::stdio();
            return Ok(());
        }
        "serve" if args.len() == 1 => return crate::publish::serve(),
        "publish" if args.len() == 1 => return crate::publish::client(),
        "--help" | "-h" | "help" => {
            println!("{HELP}");
            return Ok(());
        }
        "--version" | "-V" => {
            println!("telltale {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    let spec = parse(args)?;
    let (tx, rx) = smol::channel::bounded(64);
    std::thread::spawn(move || read(io::stdin().lock(), tx));
    live::start(spec, rx);
    Ok(())
}

pub fn duration(s: &str) -> Result<Duration, String> {
    let (v, scale) = if let Some(n) = s.strip_suffix("ms") {
        (n, 1)
    } else {
        (s.strip_suffix('s').unwrap_or(s), 1000)
    };
    let ms = v
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(scale))
        .filter(|n| (1..=86_400_000).contains(n))
        .ok_or("use a delay from 1ms to 86400s")?;
    Ok(Duration::from_millis(ms))
}

fn parse(args: &[String]) -> Result<Spec, String> {
    let (mut s, flags) = if args[0] == "layout" {
        let path = args.get(1).ok_or("usage: telltale layout FILE [options]")?;
        (crate::layout::load(path)?, &args[2..])
    } else {
        let view: View = serde_json::from_value(args[0].clone().into())
            .map_err(|_| format!("unknown view {:?}. Try --help", args[0]))?;
        (Spec::new(view), &args[1..])
    };
    let view = s.view;
    let mut save = None;
    for pair in flags.chunks(2) {
        let [key, v] = pair else {
            return Err(format!("missing value for {}", pair[0]));
        };
        let invalid = || format!("invalid value for {key}");
        match key.as_str() {
            "--theme" => s.theme = v.clone(),
            "--save-layout" if save.is_none() => save = Some(v),
            "--title" => s.title = v.clone(),
            "--width" => s.width = v.parse().map_err(|_| invalid())?,
            "--height" => s.height = v.parse().map_err(|_| invalid())?,
            "--close-after" => s.close_after = Some(duration(v)?),
            "--format" if v == "jsonl" => s.format = Format::Jsonl,
            "--format" if v == "text" => {
                s.format = Format::Text;
                s.field = None;
            }
            "--field" => s.field = Some(v.clone()),
            "--unit"
                if matches!(
                    view,
                    View::Chart | View::Ring | View::Bar | View::Gauge | View::Rows
                ) =>
            {
                s.unit = v.clone()
            }
            "--max" if matches!(view, View::Chart | View::Ring | View::Bar | View::Gauge) => {
                s.max = Some(v.parse().map_err(|_| invalid())?)
            }
            "--samples" if matches!(view, View::Text | View::Chart | View::Rows | View::Table) => {
                s.samples = v.parse().map_err(|_| invalid())?
            }
            _ => {
                return Err(format!(
                    "unsupported option {key} for {}. Try --help",
                    args[0]
                ));
            }
        }
    }
    s.validate()?;
    if let Some(path) = save {
        crate::layout::save(&s, path)?;
    }
    Ok(s)
}

pub const LIMIT: usize = 64 * 1024;
/// Discard an oversized record through its delimiter without allocating the whole line.
pub fn record(input: &mut impl BufRead) -> io::Result<Option<Result<String, String>>> {
    let mut buf = Vec::new();
    let len = (&mut *input)
        .take((LIMIT + 1) as u64)
        .read_until(b'\n', &mut buf)?;
    if len == 0 {
        return Ok(None);
    }
    if buf.last() == Some(&b'\n') {
        buf.pop();
    }
    if buf.len() > LIMIT {
        input.skip_until(b'\n')?;
        return Ok(Some(Err("Skipped a line over 64 KiB".into())));
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    Ok(Some(
        String::from_utf8(buf).map_err(|_| "Skipped non-UTF-8 input".into()),
    ))
}

fn read(mut input: impl BufRead, tx: Sender<Event>) {
    loop {
        let event = match record(&mut input) {
            Ok(Some(line)) => Event::Data(line),
            Ok(None) => break,
            Err(e) => {
                let _ = tx.send_blocking(Event::Data(Err(e.to_string())));
                break;
            }
        };
        if tx.send_blocking(event).is_err() {
            return;
        }
    }
    let _ = tx.send_blocking(Event::End);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn framing_recovers_after_bad_records() {
        let mut bytes = vec![b'a'; LIMIT + 500];
        bytes.extend_from_slice(b"\n\xff\n42\r\n43");
        let mut data = bytes.as_slice();
        for _ in 0..2 {
            assert!(record(&mut data).unwrap().unwrap().is_err())
        }
        for v in ["42", "43"] {
            assert_eq!(record(&mut data).unwrap(), Some(Ok(v.into())))
        }
        assert!(record(&mut data).unwrap().is_none());
    }
    #[test]
    fn rejects_bad_options_before_startup() {
        let parsed = |s: &str| parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>());
        for invalid in [
            "chart --field x",
            "chart --format jsonl",
            "text --unit MB",
            "text --samples 0",
            "bar --max NaN",
            "chart --close-after 0s",
            "table --title",
            "chart --width inf",
        ] {
            assert!(parsed(invalid).is_err(), "{invalid}");
        }
        assert_eq!(
            parsed("chart --format jsonl --field rate --close-after 2s")
                .unwrap()
                .close_after,
            Some(Duration::from_secs(2))
        );
    }
}
