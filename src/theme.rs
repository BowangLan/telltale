//! Tokens follow amenus-ui's t3code profile, tightened for desktop density.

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
        // The profile's chart colors, the same in both modes.
        let series: &[&str] = &["#2563eb", "#0891b2", "#16a34a", "#eab308", "#dc2626"];
        let mut theme = if dark {
            Self {
                bg: h("#000000"),
                raised: h("#111111"),
                fg: h("#f5f5f5"),
                muted: h("#a3a3a3"),
                // Neutrals are alpha over the surface, so they hold up when the
                // panel is translucent and the backdrop changes.
                border: h("#ffffff14"),
                track: h("#ffffff1c"),
                hover: h("#ffffff0a"),
                accent: h("#346bf1"),
                good: h("#00d492"),
                warn: h("#ffba00"),
                bad: h("#ff6467"),
                palette: vec![],
                radius: cfg.radius,
                opacity: cfg.opacity.clamp(0.2, 1.0),
                font: cfg.font.clone().into(),
                mono: cfg.mono.clone().into(),
            }
        } else {
            Self {
                bg: h("#fcfcfc"),
                raised: h("#ffffff"),
                fg: h("#18181b"),
                muted: h("#71717a"),
                // The profile's opaque #e4e4e7, #d4d4d8 and #f4f4f5, as alpha over #fcfcfc.
                border: h("#00000018"),
                track: h("#00000029"),
                hover: h("#00000008"),
                accent: h("#1b4ed8"),
                good: h("#007a55"),
                warn: h("#bb4d00"),
                bad: h("#c10007"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_colors_parse_in_both_modes() {
        let dark = Theme::new(&ThemeConfig::default(), true);
        let light = Theme::new(&ThemeConfig { mode: "light".into(), ..Default::default() }, false);
        assert_eq!(dark.palette.len(), 5);
        assert!(dark.border.a < 0.1 && light.border.a < 0.1, "neutrals stay translucent");
    }
}
