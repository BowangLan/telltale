use std::collections::HashMap;

use serde::Deserialize;

pub const DEFAULT_CONFIG: &str = include_str!("../default.toml");

#[derive(Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub theme: ThemeConfig,
    pub agent: AgentConfig,
    #[serde(rename = "source")]
    pub sources: Vec<SourceConfig>,
    #[serde(rename = "panel")]
    pub panels: Vec<PanelConfig>,
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeConfig {
    /// "dark" | "light" | "system"
    pub mode: String,
    pub accent: Option<String>,
    pub radius: f32,
    pub font: String,
    pub mono: String,
    /// Panel background opacity; below 1.0 the desktop blurs through.
    pub opacity: f32,
    /// macOS window frame around panels: rounded corners, hairline border, shadow.
    pub border: bool,
    /// Series colors, in fixed order.
    pub palette: Vec<String>,
    /// Token overrides: background, raised, foreground, muted, border, track, hover, good, warn, bad.
    pub colors: HashMap<String, String>,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            mode: "dark".into(),
            accent: None,
            radius: 8.0,
            font: ".SystemUIFont".into(),
            mono: "Menlo".into(),
            opacity: 0.88,
            border: true,
            palette: vec![],
            colors: HashMap::new(),
        }
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct AgentConfig {
    /// "claude" | "codex"
    pub default: String,
    /// Commands run in the config directory; the prompt arrives on stdin.
    pub claude: Vec<String>,
    pub codex: Vec<String>,
}

impl Default for AgentConfig {
    fn default() -> Self {
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect();
        Self {
            default: "claude".into(),
            claude: v(&["claude", "-p", "--permission-mode", "acceptEdits", "--allowedTools", "Bash"]),
            codex: v(&["codex", "exec", "--sandbox", "workspace-write", "--skip-git-repo-check"]),
        }
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct PanelConfig {
    pub title: String,
    pub width: f32,
    /// Fixed height (content scrolls). Omit to fit the content.
    pub height: Option<f32>,
    /// Always-on-top panel on every Space that never steals focus.
    pub floating: bool,
    pub x: Option<f32>,
    pub y: Option<f32>,
    /// Grid columns; each widget takes `span` of them.
    pub columns: u16,
    #[serde(rename = "widget")]
    pub widgets: Vec<WidgetConfig>,
}

impl Default for PanelConfig {
    fn default() -> Self {
        Self {
            title: "Panel".into(),
            width: 280.0,
            height: None,
            floating: false,
            x: None,
            y: None,
            columns: 1,
            widgets: vec![],
        }
    }
}

#[derive(serde::Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum View {
    #[default]
    Rows,
    Table,
    Bar,
    Ring,
    Gauge,
    Chart,
    Text,
}

#[derive(serde::Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    Text,
    Json,
    Jsonl,
}

#[derive(Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct SourceConfig {
    pub id: String,
    pub command: String,
    #[serde(default = "default_interval")]
    pub interval: f32,
    #[serde(default)]
    pub stream: bool,
    #[serde(default)]
    pub format: Format,
}

fn default_interval() -> f32 {
    2.0
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct WidgetConfig {
    pub view: View,
    /// Named sources own their schedule. Options distinguish omitted keys from explicit defaults.
    pub source: Option<String>,
    /// Top-level key in a JSON object.
    pub field: Option<String>,
    /// Resolved before window creation. Panel equality also detects changes to shared inputs.
    #[serde(skip)]
    pub input: SourceConfig,
    pub command: Option<String>,
    pub interval: Option<f32>,
    pub stream: Option<bool>,
    /// Section heading above the widget.
    pub title: Option<String>,
    pub label: Option<String>,
    /// rows: label per output line. gauge: names of the three zones.
    pub labels: Vec<String>,
    /// table: column headings.
    pub columns: Vec<String>,
    pub span: u16,
    /// Full scale for bar, ring, gauge (default 100) and chart (default: auto).
    pub max: Option<f64>,
    pub unit: String,
    /// Series colors for this widget, overriding the theme palette.
    pub colors: Vec<String>,
    /// rows: show a color swatch per row.
    pub legend: bool,
    pub delimiter: Option<String>,
    /// gauge: where the warn and bad zones start.
    pub thresholds: Option<[f64; 2]>,
    /// chart: readings kept.
    pub samples: usize,
    /// chart: plot height in px.
    pub height: f32,
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self {
            view: View::Rows,
            source: None,
            field: None,
            input: SourceConfig::default(),
            command: None,
            interval: None,
            stream: None,
            title: None,
            label: None,
            labels: vec![],
            columns: vec![],
            span: 1,
            max: None,
            unit: String::new(),
            colors: vec![],
            legend: false,
            delimiter: None,
            thresholds: None,
            samples: 60,
            height: 56.0,
        }
    }
}

impl WidgetConfig {
    fn resolve(&self, sources: &HashMap<&str, &SourceConfig>) -> Result<SourceConfig, String> {
        if let Some(id) = &self.source {
            if self.command.is_some() || self.interval.is_some() || self.stream.is_some() {
                return Err(format!("source {id:?} owns command, interval and stream"));
            }
            return sources.get(id.as_str()).copied().cloned()
                .ok_or_else(|| format!("unknown source {id:?}"));
        }
        let command = self.command.as_ref().filter(|c| !c.trim().is_empty())
            .ok_or("provide a command or a source")?;
        let interval = self.interval.unwrap_or_else(default_interval);
        validate_interval(interval)?;
        Ok(SourceConfig {
            id: String::new(), // Inline commands are private to their widget.
            command: command.clone(),
            interval,
            stream: self.stream.unwrap_or_default(),
            format: Format::Text,
        })
    }
}

fn validate_interval(interval: f32) -> Result<(), String> {
    if std::time::Duration::try_from_secs_f32(interval).is_err() {
        return Err("interval must be a finite, nonnegative duration".into());
    }
    Ok(())
}

pub fn parse(text: &str) -> Result<Config, String> {
    let mut config: Config = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut sources = HashMap::new();
    for source in &config.sources {
        if source.id.trim().is_empty() || source.command.trim().is_empty() {
            return Err("each source needs a nonempty id and command".into());
        }
        if sources.insert(source.id.as_str(), source).is_some() {
            return Err(format!("duplicate source {:?}", source.id));
        }
        if source.format == Format::Jsonl && !source.stream {
            return Err(format!("source {:?}: jsonl requires stream = true", source.id));
        }
        validate_interval(source.interval).map_err(|e| format!("source {:?}: {e}", source.id))?;
    }
    for (i, panel) in config.panels.iter_mut().enumerate() {
        for (j, widget) in panel.widgets.iter_mut().enumerate() {
            let context = |e: String| format!("panel {}, widget {}: {e}", i + 1, j + 1);
            widget.input = widget.resolve(&sources).map_err(context)?;
            match (widget.input.format, widget.field.as_deref()) {
                (Format::Text, None) => {}
                (Format::Text, Some(_)) => return Err(context("field needs a JSON source".into())),
                (_, Some(key)) if !key.trim().is_empty() => {}
                _ => return Err(context("select a field from the JSON source".into())),
            }
        }
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_parses() {
        let config = parse(DEFAULT_CONFIG).unwrap();
        assert!(!config.panels.is_empty());
        assert!(config.panels.iter().all(|p| !p.widgets.is_empty()));
        assert!(config.panels.iter().flat_map(|p| &p.widgets).all(|w| !w.input.command.is_empty()));
    }

    const SHARED: &str = r#"
[[source]]
id = "load"
command = "echo 42"
interval = 0
[[panel]]
[[panel.widget]]
source = "load"
[[panel]]
[[panel.widget]]
source = "load"
"#;

    #[test]
    fn resolves_sources_across_panels_and_keeps_inline_defaults() {
        let cfg = parse(&format!("{SHARED}\n[[panel.widget]]\ncommand = 'date'")).unwrap();
        let first = &cfg.panels[0].widgets[0].input;
        assert_eq!(first, &cfg.panels[1].widgets[0].input);
        assert_eq!(first.interval, 0.0);
        let inline = &cfg.panels[1].widgets[1].input;
        assert!(inline.id.is_empty() && !inline.stream);
        assert_eq!(inline.interval, 2.0);
    }

    #[test]
    fn shared_input_edits_invalidate_unchanged_widget_references() {
        let before = parse(SHARED).unwrap();
        let after = parse(&SHARED.replace("echo 42", "echo 43")).unwrap();
        assert_ne!(before.panels[0].widgets, after.panels[0].widgets);
        assert_ne!(before.panels[1].widgets, after.panels[1].widgets);
    }

    #[test]
    fn invalid_sources_fail_before_reload() {
        for extra in ["command = 'date'", "stream = false", "interval = 2"] {
            assert!(parse(&format!("{SHARED}{extra}")).is_err());
        }
        assert!(parse(&format!("{SHARED}{SHARED}")).is_err());
        assert!(parse(&SHARED.replace("id = \"load\"", "id = 'other'")).is_err());
        assert!(parse(&SHARED.replace("interval = 0", "interval = inf")).is_err());
        assert!(parse("[[panel]]\n[[panel.widget]]").is_err());
    }

    #[test]
    fn field_and_source_format_must_agree() {
        let selected = SHARED.replace("source = \"load\"", "source = 'load'\nfield = 'used'");
        assert!(parse(&selected).is_err());
        assert!(parse(&SHARED.replace("interval = 0", "format = 'json'")).is_err());
        assert!(parse(&selected.replace("interval = 0", "format = 'json'")).is_ok());
        let lines = selected.replace("interval = 0", "format = 'jsonl'");
        assert!(parse(&lines).is_err());
        assert!(parse(&lines.replace("format =", "stream = true\nformat =")).is_ok());
        assert!(parse(&selected.replace("interval = 0", "format = 'invalid'")).is_err());
    }

    #[test]
    fn typos_are_errors_not_silently_dropped() {
        assert!(parse("[[panel]]\n[[panel.widget]]\nveiw = \"bar\"").is_err());
    }
}
