//! Tokens follow amenus-ui's neutral profile, tightened for desktop density.

use gpui::{Global, Hsla, Rgba, SharedString};

use crate::config::ThemeConfig;

/// Inline padding shared by every row, heading and plot, so content lines up
/// while separators run edge to edge.
pub const PAD: f32 = 12.0;
pub const TEXT: f32 = 12.0;
pub const TEXT_XS: f32 = 11.0;
pub const ROW: f32 = 22.0;

#[derive(Clone)]
pub struct Theme {
    pub bg: Hsla,
    pub raised: Hsla,
    pub fg: Hsla,
    pub muted: Hsla,
    pub border: Hsla,
    pub track: Hsla,
    pub hover: Hsla,
    pub accent: Hsla,
    pub good: Hsla,
    pub warn: Hsla,
    pub bad: Hsla,
    pub palette: Vec<Hsla>,
    pub radius: f32,
    pub opacity: f32,
    pub font: SharedString,
    pub mono: SharedString,
}

impl Global for Theme {}

pub fn hex(s: &str) -> Option<Hsla> {
    Rgba::try_from(s).ok().map(Into::into)
}

fn h(s: &str) -> Hsla {
    hex(s).expect("built-in color")
}

impl Theme {
    pub fn new(cfg: &ThemeConfig, system_dark: bool) -> Self {
        let dark = match cfg.mode.as_str() {
            "light" => false,
            "system" => system_dark,
            _ => true,
        };
        // Series steps are selected per mode, not flipped: each set is validated
        // against its own surface for colorblind separation and contrast.
        let series: &[&str] = if dark {
            &["#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#0aac23", "#9887ef", "#eb6263"]
        } else {
            &["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647"]
        };
        let mut theme = if dark {
            Self {
                bg: h("#09090b"),
                raised: h("#18181b"),
                fg: h("#fafafa"),
                muted: h("#a1a1aa"),
                // Neutrals are alpha over the surface, so they hold up when the
                // panel is translucent and the backdrop changes.
                border: h("#ffffff").opacity(0.10),
                track: h("#ffffff").opacity(0.12),
                hover: h("#ffffff").opacity(0.08),
                accent: h(series[0]),
                good: h("#22c55e"),
                warn: h("#eab308"),
                bad: h("#ef4444"),
                palette: vec![],
                radius: cfg.radius,
                opacity: cfg.opacity.clamp(0.2, 1.0),
                font: cfg.font.clone().into(),
                mono: cfg.mono.clone().into(),
            }
        } else {
            Self {
                bg: h("#ffffff"),
                raised: h("#f4f4f5"),
                fg: h("#18181b"),
                muted: h("#6b6b75"),
                border: h("#000000").opacity(0.10),
                track: h("#000000").opacity(0.10),
                hover: h("#000000").opacity(0.05),
                accent: h(series[0]),
                good: h("#16a34a"),
                warn: h("#eab308"),
                bad: h("#dc2626"),
                palette: vec![],
                radius: cfg.radius,
                opacity: cfg.opacity.clamp(0.2, 1.0),
                font: cfg.font.clone().into(),
                mono: cfg.mono.clone().into(),
            }
        };
        theme.palette = cfg.palette.iter().filter_map(|c| hex(c)).collect();
        if theme.palette.is_empty() {
            theme.palette = series.iter().map(|c| h(c)).collect();
        }
        if let Some(accent) = cfg.accent.as_deref().and_then(hex) {
            theme.accent = accent;
        }
        for (name, value) in &cfg.colors {
            let Some(color) = hex(value) else { continue };
            match name.as_str() {
                "background" => theme.bg = color,
                "raised" => theme.raised = color,
                "foreground" => theme.fg = color,
                "muted" => theme.muted = color,
                "border" => theme.border = color,
                "track" => theme.track = color,
                "hover" => theme.hover = color,
                "good" => theme.good = color,
                "warn" => theme.warn = color,
                "bad" => theme.bad = color,
                _ => {}
            }
        }
        theme
    }

    /// Color of series `i`: the widget's own color if it set one, else the palette slot.
    pub fn series(&self, i: usize, overrides: &[String]) -> Hsla {
        overrides
            .get(i)
            .and_then(|c| hex(c))
            .unwrap_or(self.palette[i % self.palette.len()])
    }
}
