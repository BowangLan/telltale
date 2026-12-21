//! Decode once per source. Every view selects independently, including on replay.

use std::rc::Rc;

use serde_json::Value;

use crate::{config::Format, runner::Reading};

#[derive(Clone)]
pub enum Sample {
    Text(Rc<str>),
    Object(Rc<serde_json::Map<String, Value>>),
    Error(Rc<str>),
}

impl Sample {
    pub fn decode(format: Format, reading: Reading) -> Self {
        let output = match reading {
            Ok(text) => text,
            Err(error) => return Self::Error(error.into()),
        };
        if format == Format::Text {
            return Self::Text(output.into());
        }
        match serde_json::from_str(&output) {
            Ok(Value::Object(fields)) => Self::Object(Rc::new(fields)),
            Ok(_) => Self::Error("expected a JSON object".into()),
            Err(error) => Self::Error(format!("invalid JSON: {error}").into()),
        }
    }

    pub fn select(&self, field: Option<&str>) -> Reading {
        match self {
            Self::Text(output) => Ok(output.to_string()),
            Self::Error(error) => Err(error.to_string()),
            Self::Object(fields) => {
                let key = field.ok_or("missing JSON field selector")?;
                let value = fields
                    .get(key)
                    .ok_or_else(|| format!("missing field {key:?}"))?;
                // A flat array maps directly to the existing one-value-per-line format.
                let scalar = |v: &Value| match v {
                    Value::Number(_) | Value::Bool(_) => Ok(v.to_string()),
                    Value::String(s) => Ok(s.clone()),
                    _ => Err(format!("expected a scalar or flat array in field {key:?}")),
                };
                match value {
                    Value::Array(items) => items
                        .iter()
                        .map(scalar)
                        .collect::<Result<Vec<_>, _>>()
                        .map(|lines| lines.join("\n")),
                    value => scalar(value),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_independent_and_text_stays_literal() {
        let json = r#"{"parts":[4,2.5],"label":"42 GB","ok":true,"invalid":null}"#;
        let sample = Sample::decode(Format::Json, Ok(json.into()));
        assert!(sample.select(Some("missing")).is_err());
        assert!(sample.select(Some("invalid")).is_err());
        assert_eq!(sample.select(Some("parts")).unwrap(), "4\n2.5");
        assert_eq!(sample.select(Some("label")).unwrap(), "42 GB");
        assert_eq!(sample.select(Some("ok")).unwrap(), "true");
        assert_eq!(
            Sample::decode(Format::Text, Ok(json.into()))
                .select(None)
                .unwrap(),
            json
        );
    }

    #[test]
    fn starter_memory_panel_uses_one_consistent_sample() {
        let config = crate::config::parse(crate::config::DEFAULT_CONFIG).unwrap();
        let memory = config.sources.iter().find(|s| s.id == "memory").unwrap();
        // Exercise the actual awk program on Linux as well as macOS.
        let fixtures = r#"
            sysctl() {
                case "$2" in
                    hw.memsize) echo 8589934592 ;;
                    vm.swapusage) echo 'total = 2048.00M used = 512.00M free = 1536.00M' ;;
                esac
            }
            memory_pressure() { echo 'System-wide memory free percentage: 60%'; }
            vm_stat() {
                echo 'Mach Virtual Memory Statistics: (page size of 16384 bytes)
Pages free: 131072.
Pages wired down: 65536.
Pages occupied by compressor: 32768.
Anonymous pages: 163840.
Pages purgeable: 32768.'
            }
        "#;
        let output = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(format!("{fixtures}\n{}", memory.command))
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        let sample = Sample::decode(memory.format, Ok(String::from_utf8(output.stdout).unwrap()));
        let values: Vec<_> = config.panels[0]
            .widgets
            .iter()
            .filter(|w| w.source.as_deref() == Some("memory"))
            .map(|w| sample.select(w.field.as_deref()).unwrap())
            .collect();
        assert_eq!(
            values,
            [
                "40",
                "25.0\n12.5\n6.25",
                "43.75",
                "3.50 GB",
                "25.0\n12.5\n6.25",
                "2.00 GB\n1.00 GB\n0.50 GB",
                "2.00 GB\n0.50 GB\n40%",
            ]
        );
    }

    #[test]
    fn bad_stream_lines_do_not_poison_the_next_record() {
        let mut results = Vec::new();
        let command = r#"printf '%s\n' '{"n":1}' 'broken' '[]' '{"n":2}'"#;
        smol::block_on(crate::runner::run(command, 0.0, true, |reading| {
            results.push(Sample::decode(Format::Jsonl, reading).select(Some("n")));
        }));
        assert_eq!(results.len(), 4);
        assert_eq!(results[0], Ok("1".into()));
        assert!(results[1].is_err() && results[2].is_err());
        assert_eq!(results[3], Ok("2".into()));
    }
}
