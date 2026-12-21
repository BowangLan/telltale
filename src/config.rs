use std::collections::HashMap;

use serde::Deserialize;

pub const DEFAULT_CONFIG: &str = include_str!("../default.toml");

#[derive(Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub theme: ThemeConfig,
    pub agent: AgentConfig,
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

#[derive(Deserialize, Clone, Copy, PartialEq, Debug, Default)]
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

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct WidgetConfig {
    pub view: View,
    /// Run with `/bin/sh -c`.
    pub command: String,
    /// Seconds between runs. 0 runs once.
    pub interval: f32,
    /// Long-running command: every stdout line is a new reading.
    pub stream: bool,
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
            command: String::new(),
            interval: 2.0,
            stream: false,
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

pub fn parse(text: &str) -> Result<Config, String> {
    toml::from_str(text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_parses() {
        let config = parse(DEFAULT_CONFIG).unwrap();
        assert!(!config.panels.is_empty());
        assert!(config.panels.iter().all(|p| !p.widgets.is_empty()));
        assert!(config.panels.iter().flat_map(|p| &p.widgets).all(|w| !w.command.is_empty()));
    }

    #[test]
    fn typos_are_errors_not_silently_dropped() {
        assert!(parse("[[panel]]\n[[panel.widget]]\nveiw = \"bar\"").is_err());
    }
}
