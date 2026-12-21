//! Layouts contain a display recipe. Binding prints a reference to a local
//! source, and never reads or modifies the dashboard.
use crate::live::Spec;
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
};

const MAX_BYTES: u64 = 16 * 1024;

pub fn save(spec: &Spec, path: &str) -> Result<(), String> {
    spec.validate()?;
    let bytes = serde_json::to_vec_pretty(spec).map_err(|e| e.to_string())?;
    File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut f| f.write_all(&bytes))
        .map_err(|e| format!("{path}: {e}"))
}

pub fn load(path: &str) -> Result<Spec, String> {
    let meta = fs::metadata(path).map_err(|e| format!("{path}: {e}"))?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err("expected a regular layout file up to 16 KiB".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{path}: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("layout too large".into());
    }
    let spec: Spec = serde_json::from_slice(&bytes).map_err(|e| format!("{path}: {e}"))?;
    spec.validate()?;
    Ok(spec)
}

pub fn bind(spec: &Spec, source: &str) -> Result<String, String> {
    if source.trim().is_empty() {
        return Err("provide a named source".into());
    }
    let widget = serde_json::json!({
        "view":spec.view, "source":source, "samples":spec.samples, "unit":spec.unit,
        "height":(spec.height-112.).max(32.), "field":spec.field, "max":spec.max,
    });
    let mut widget = widget.as_object().unwrap().clone();
    widget.retain(|_, v| !v.is_null());
    let doc = serde_json::json!({"panel":[{
        "title":spec.title, "width":spec.width, "height":spec.height,
        "floating":true, "widget":[widget]
    }]});
    toml::to_string_pretty(&doc).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{self, Format, View};
    #[test]
    fn layouts_exclude_session_data_and_reject_extra_keys() {
        let mut s = Spec::new(View::Chart);
        s.close_after = Some(std::time::Duration::from_secs(10));
        let path = std::env::temp_dir().join(format!("layout-{}.json", std::process::id()));
        let p = path.to_str().unwrap();
        save(&s, p).unwrap();
        assert!(save(&s, p).is_err());
        assert!(load(p).unwrap().close_after.is_none());
        for key in ["command", "close_after", "readings", "actions", "source"] {
            let mut value = serde_json::to_value(&s).unwrap();
            value[key] = "no".into();
            fs::write(p, value.to_string()).unwrap();
            assert!(load(p).is_err());
        }
        fs::write(p, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert!(load(p).is_err());
        fs::remove_file(p).unwrap();
    }

    #[test]
    fn bound_output_round_trips_through_dashboard_parser() {
        let mut spec = Spec::new(View::Chart);
        spec.format = Format::Jsonl;
        spec.field = Some("rate".into());
        spec.title = "x\"\n[[panel]]".into();
        let panel = bind(&spec, "import").unwrap();
        let config = config::parse(&format!(
            r#"[[source]]
id="import"
command="echo example"
format="jsonl"
stream=true
{panel}"#
        ))
        .unwrap();
        assert_eq!(config.panels.len(), 1);
        assert_eq!(config.panels[0].title, spec.title);
        assert_eq!(config.panels[0].widgets[0].field, spec.field);
        assert!(bind(&spec, "  ").is_err());
    }
}
