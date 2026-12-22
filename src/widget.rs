//! A widget renders readings from a private or shared source.

use std::{
    collections::VecDeque,
    f32::consts::{PI, TAU},
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt as _, AnyElement, Bounds, ContentMask, Context, Entity, FontWeight,
    Hsla, LineCap, LineJoin, Path, PathBuilder, PathStyle, Pixels, Point, SharedString,
    StrokeOptions, Subscription, Window, canvas, div, fill, point, prelude::*, px,
    pulsating_between, relative, size,
};

use crate::{
    config::{View, WidgetConfig},
    sample::Sample,
    source::Source,
    theme::{PAD, ROW, TEXT_XS, Theme},
};

/// How long geometry takes to settle on a new reading.
const SETTLE: f32 = 0.5;

pub struct Widget {
    cfg: WidgetConfig,
    rows: Vec<Vec<String>>,
    raw: String,
    to: Vec<f64>,
    from: Vec<f64>,
    changed: Instant,
    history: VecDeque<f64>,
    error: Option<SharedString>,
    loaded: bool,
    /// Set by the panel: the header's line already sits above the first grid row.
    pub first_row: bool,
    _source: Entity<Source>,
    _subscription: Subscription,
    settle: f32,
}

impl Widget {
    pub fn new(cfg: WidgetConfig, cx: &mut Context<Self>) -> Self {
        let source = Source::acquire(cfg.input.clone(), cx);
        Self::attach(cfg, source, cx)
    }

    pub fn attach(cfg: WidgetConfig, source: Entity<Source>, cx: &mut Context<Self>) -> Self {
        let input = &cfg.input;
        let settle = if input.interval > 0.0 && !input.stream {
            SETTLE.min(input.interval)
        } else {
            SETTLE
        };
        let subscription = cx.subscribe(&source, |widget, _, sample, cx| {
            widget.apply(sample, cx);
        });
        // A one-shot source may already have finished before a second window opens.
        let latest = source.read(cx).latest.clone();
        let mut widget = Self {
            cfg,
            rows: vec![],
            raw: String::new(),
            to: vec![],
            from: vec![],
            changed: Instant::now(),
            history: VecDeque::new(),
            error: None,
            loaded: false,
            first_row: false,
            _source: source,
            _subscription: subscription,
            settle,
        };
        if let Some(sample) = latest {
            widget.apply(&sample, cx);
        }
        widget
    }

    pub fn first_line(&self) -> Option<&str> {
        self.raw.lines().next()
    }

    pub fn reset_history(&mut self) {
        self.history.clear();
    }

    fn apply(&mut self, sample: &Sample, cx: &mut Context<Self>) {
        match sample.select(self.cfg.field.as_deref()) {
            Err(error) => self.error = Some(error.into()),
            Ok(out) => {
                self.error = None;
                let to = numbers(&out);
                // Start from what is on screen now, so an update that lands
                // mid-animation redirects instead of jumping.
                self.from = self.shown(to.len());
                self.to = to;
                self.changed = Instant::now();
                if self.cfg.view == View::Chart
                    && let Some(value) = self.to.first()
                {
                    self.history.push_back(*value);
                    while self.history.len() > self.cfg.samples.max(2) + 1 {
                        self.history.pop_front();
                    }
                }
                self.rows = rows(&out, &self.cfg);
                self.raw = out.trim_end().to_string();
            }
        }
        self.loaded = true;
        cx.notify();
    }

    /// Eased 0..1 progress toward the latest reading.
    fn progress(&self) -> f32 {
        let t = (self.changed.elapsed().as_secs_f32() / self.settle).min(1.0);
        1.0 - (1.0 - t).powi(3)
    }

    fn shown(&self, n: usize) -> Vec<f64> {
        let t = self.progress() as f64;
        (0..n)
            .map(|i| {
                let from = self.from.get(i).copied().unwrap_or(0.0);
                let to = self.to.get(i).copied().unwrap_or(0.0);
                from + (to - from) * t
            })
            .collect()
    }

    fn fractions(&self) -> Vec<f32> {
        let max = self.cfg.max.unwrap_or(100.0).max(f64::EPSILON);
        self.shown(self.to.len())
            .iter()
            .map(|v| (v / max).clamp(0.0, 1.0) as f32)
            .collect()
    }

    fn total(&self) -> String {
        format!("{}{}", fmt(self.to.iter().sum()), self.cfg.unit)
    }

    fn label_row(&self, th: &Theme, value: String) -> Option<AnyElement> {
        let label = self.cfg.label.clone()?;
        Some(
            div()
                .h(px(ROW))
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_color(th.muted).child(label))
                .child(value)
                .into_any_element(),
        )
    }

    fn rows_view(&self, th: &Theme) -> AnyElement {
        let single = self.rows.len() == 1;
        let swatches = self.cfg.legend || !self.cfg.colors.is_empty();
        div()
            .px(px(PAD))
            .flex()
            .flex_col()
            .children(self.rows.iter().enumerate().map(|(i, cells)| {
                let configured = self.cfg.labels.get(i).cloned();
                let (label, value) = match cells.as_slice() {
                    [value] => (
                        configured.or(single.then(|| self.cfg.label.clone()).flatten()),
                        value.clone(),
                    ),
                    [label, rest @ ..] => (configured.or(Some(label.clone())), rest.join(" ")),
                    [] => (configured, String::new()),
                };
                div()
                    .h(px(ROW))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .when(swatches, |row| {
                        row.child(
                            div()
                                .size(px(8.0))
                                .flex_none()
                                .rounded(px(2.0))
                                .bg(th.series(i, &self.cfg.colors)),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_color(th.muted)
                            .child(label.unwrap_or_default()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .child(format!("{value}{}", self.cfg.unit)),
                    )
            }))
            .into_any_element()
    }

    fn table_view(&self, th: &Theme) -> AnyElement {
        let cell = |i: usize, text: String, th: &Theme| {
            if i == 0 {
                div().flex_1().truncate().child(text)
            } else {
                div().flex_none().text_color(th.muted).child(text)
            }
        };
        let hover = th.hover;
        div()
            .flex()
            .flex_col()
            .when(!self.cfg.columns.is_empty(), |table| {
                table.child(
                    div()
                        .h(px(ROW))
                        .px(px(PAD))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .text_size(px(TEXT_XS))
                        .text_color(th.muted)
                        .children(self.cfg.columns.iter().enumerate().map(|(i, name)| {
                            if i == 0 {
                                div().flex_1().child(name.clone())
                            } else {
                                div().flex_none().child(name.clone())
                            }
                        })),
                )
            })
            .children(self.rows.iter().enumerate().map(|(r, cells)| {
                let last = cells.len().saturating_sub(1);
                // The highlight is inset 6px, yet text still starts at PAD.
                div()
                    .id(("row", r))
                    .h(px(24.0))
                    .mx(px(PAD - 6.0))
                    .px(px(6.0))
                    .rounded(px(th.radius * 0.75))
                    .hover(move |style| style.bg(hover))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .children(cells.iter().enumerate().map(|(i, text)| {
                        let el = cell(i, text.clone(), th);
                        if i == last && i > 0 { el.text_color(th.fg) } else { el }
                    }))
            }))
            .into_any_element()
    }

    fn bar_view(&self, th: &Theme) -> AnyElement {
        div()
            .px(px(PAD))
            .py(px(4.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(self.label_row(th, self.total()))
            .child(
                div()
                    .h(px(8.0))
                    .w_full()
                    .rounded_full()
                    .bg(th.track)
                    .flex()
                    .gap(px(2.0))
                    .overflow_hidden()
                    .children(self.fractions().into_iter().enumerate().map(|(i, f)| {
                        div()
                            .h_full()
                            .w(relative(f))
                            .rounded_full()
                            .bg(th.series(i, &self.cfg.colors))
                    })),
            )
            .into_any_element()
    }

    fn ring_view(&self, th: &Theme) -> AnyElement {
        let fracs = self.fractions();
        let colors: Vec<Hsla> = (0..fracs.len()).map(|i| th.series(i, &self.cfg.colors)).collect();
        let track = th.track;
        div()
            .px(px(PAD))
            .py(px(6.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .child(
                div()
                    .relative()
                    .size(px(84.0))
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| paint_ring(bounds, &fracs, &colors, track, window),
                        )
                        .size_full(),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(17.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.total()),
                    ),
            )
            .children(
                self.cfg
                    .label
                    .clone()
                    .map(|label| div().text_color(th.muted).child(label)),
            )
            .into_any_element()
    }

    fn gauge_view(&self, th: &Theme) -> AnyElement {
        let max = self.cfg.max.unwrap_or(100.0).max(f64::EPSILON);
        let [warn_at, bad_at] = self.cfg.thresholds.unwrap_or([max * 0.6, max * 0.85]);
        let value = self.to.first().copied().unwrap_or(0.0);
        let zone = if value >= bad_at { 2 } else if value >= warn_at { 1 } else { 0 };
        let names = ["Normal", "Warning", "Critical"];
        let name = self.cfg.labels.get(zone).cloned().unwrap_or(names[zone].to_string());
        let zone_colors = [th.good, th.warn, th.bad];
        let stops = [0.0, (warn_at / max) as f32, (bad_at / max) as f32, 1.0];
        let needle = self.fractions().first().copied().unwrap_or(0.0);
        let ink = th.fg;
        div()
            .px(px(PAD))
            .py(px(6.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        paint_gauge(bounds, stops, zone_colors, zone, needle, ink, window)
                    },
                )
                .w(px(104.0))
                .h(px(58.0)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().size(px(6.0)).rounded_full().bg(zone_colors[zone]))
                    .child(self.cfg.label.clone().map_or(name.clone(), |l| format!("{l} · {name}"))),
            )
            .into_any_element()
    }

    fn chart_view(&self, th: &Theme) -> AnyElement {
        let history: Vec<f64> = self.history.iter().copied().collect();
        let peak = history.iter().copied().fold(0.0, f64::max);
        let max = self.cfg.max.unwrap_or(peak * 1.15).max(f64::EPSILON);
        let samples = self.cfg.samples.max(2);
        let t = self.progress();
        let color = th.series(0, &self.cfg.colors);
        let baseline = th.border;
        let latest = self.to.first().copied().unwrap_or(0.0);
        div()
            .px(px(PAD))
            .py(px(4.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(self.label_row(th, format!("{}{}", fmt(latest), self.cfg.unit)))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        paint_chart(bounds, &history, max, samples, t, color, baseline, window)
                    },
                )
                .w_full()
                .h(px(self.cfg.height)),
            )
            .into_any_element()
    }

    fn text_view(&self, th: &Theme) -> AnyElement {
        div()
            .px(px(PAD))
            .py(px(2.0))
            .flex()
            .flex_col()
            .font_family(th.mono.clone())
            .text_size(px(TEXT_XS))
            .children(
                self.raw
                    .lines()
                    .take(200)
                    .map(|line| div().truncate().child(line.to_string())),
            )
            .into_any_element()
    }
}

impl Render for Widget {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = cx.global::<Theme>().clone();
        if self.changed.elapsed().as_secs_f32() < self.settle {
            window.request_animation_frame();
        }
        let body = if let Some(error) = &self.error {
            div()
                .px(px(PAD))
                .py(px(4.0))
                .text_size(px(TEXT_XS))
                .text_color(th.bad)
                .child(error.clone())
                .into_any_element()
        } else if !self.loaded {
            div()
                .px(px(PAD))
                .py(px(7.0))
                .child(div().h(px(8.0)).w(relative(0.6)).rounded_full().bg(th.track))
                .with_animation(
                    "loading",
                    Animation::new(Duration::from_millis(1100))
                        .repeat()
                        .with_easing(pulsating_between(0.35, 1.0)),
                    |el, t| el.opacity(t),
                )
                .into_any_element()
        } else {
            match self.cfg.view {
                View::Rows => self.rows_view(&th),
                View::Table => self.table_view(&th),
                View::Bar => self.bar_view(&th),
                View::Ring => self.ring_view(&th),
                View::Gauge => self.gauge_view(&th),
                View::Chart => self.chart_view(&th),
                View::Text => self.text_view(&th),
            }
        };
        div()
            .flex()
            .flex_col()
            .children(self.cfg.title.clone().map(|title| {
                // Separator runs edge to edge; the heading aligns with row content.
                div()
                    .mt(px(4.0))
                    .pt(px(8.0))
                    .pb(px(2.0))
                    .px(px(PAD))
                    .when(!self.first_row, |el| el.border_t_1())
                    .border_color(th.border)
                    .text_size(px(TEXT_XS))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(th.muted)
                    .child(title.to_uppercase())
            }))
            .child(body)
    }
}

fn stroke(width: f32, cap: LineCap) -> PathBuilder {
    PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: cap,
        line_join: LineJoin::Round,
        ..Default::default()
    }))
}

/// Arc from angle `a0` to `a1` (radians, clockwise from 3 o'clock).
fn arc(c: Point<Pixels>, r: f32, a0: f32, a1: f32, width: f32, cap: LineCap) -> Option<Path> {
    if a1 <= a0 {
        return None;
    }
    let mut builder = stroke(width, cap);
    let steps = (((a1 - a0) / 0.05).ceil() as usize).max(1);
    for i in 0..=steps {
        let a = a0 + (a1 - a0) * i as f32 / steps as f32;
        let p = point(c.x + px(r * a.cos()), c.y + px(r * a.sin()));
        if i == 0 { builder.move_to(p) } else { builder.line_to(p) }
    }
    builder.build().ok()
}

fn paint_ring(bounds: Bounds<Pixels>, fracs: &[f32], colors: &[Hsla], track: Hsla, window: &mut Window) {
    let width = 7.0;
    let r = f32::from(bounds.size.width) / 2.0 - width / 2.0;
    let c = bounds.center();
    if let Some(path) = arc(c, r, 0.0, TAU, width, LineCap::Butt) {
        window.paint_path(path, track);
    }
    // 2px of surface between neighbouring segments.
    let (gap, cap) = if fracs.len() > 1 { (2.0 / r, LineCap::Butt) } else { (0.0, LineCap::Round) };
    let mut a = -PI / 2.0;
    for (frac, color) in fracs.iter().zip(colors) {
        let sweep = frac * TAU;
        if let Some(path) = arc(c, r, a + gap / 2.0, a + sweep - gap / 2.0, width, cap) {
            window.paint_path(path, *color);
        }
        a += sweep;
    }
}

fn paint_gauge(
    bounds: Bounds<Pixels>,
    stops: [f32; 4],
    colors: [Hsla; 3],
    active: usize,
    needle: f32,
    ink: Hsla,
    window: &mut Window,
) {
    let width = 6.0;
    let r = f32::from(bounds.size.width) / 2.0 - width / 2.0;
    let c = point(bounds.center().x, bounds.bottom() - px(6.0));
    let gap = 2.0 / r;
    for zone in 0..3 {
        let a0 = PI + stops[zone] * PI + if zone > 0 { gap / 2.0 } else { 0.0 };
        let a1 = PI + stops[zone + 1] * PI - if zone < 2 { gap / 2.0 } else { 0.0 };
        // The zone holding the needle reads at full strength; the others recede.
        let color = if zone == active { colors[zone] } else { colors[zone].opacity(0.3) };
        if let Some(path) = arc(c, r, a0, a1, width, LineCap::Butt) {
            window.paint_path(path, color);
        }
    }
    let a = PI + needle * PI;
    let mut builder = stroke(2.0, LineCap::Round);
    builder.move_to(c);
    builder.line_to(point(c.x + px((r - 9.0) * a.cos()), c.y + px((r - 9.0) * a.sin())));
    if let Ok(path) = builder.build() {
        window.paint_path(path, ink);
    }
    let hub = Bounds::centered_at(c, size(px(8.0), px(8.0)));
    window.paint_quad(fill(hub, ink).corner_radii(px(4.0)));
}

#[allow(clippy::too_many_arguments)]
fn paint_chart(
    bounds: Bounds<Pixels>,
    history: &[f64],
    max: f64,
    samples: usize,
    t: f32,
    color: Hsla,
    baseline: Hsla,
    window: &mut Window,
) {
    let bottom = bounds.bottom() - px(1.0);
    window.paint_quad(fill(
        Bounds::new(point(bounds.left(), bottom), size(bounds.size.width, px(1.0))),
        baseline,
    ));
    if history.len() < 2 {
        return;
    }
    let step = f32::from(bounds.size.width) / (samples - 1) as f32;
    let plot = f32::from(bounds.size.height) - 3.0;
    // The newest reading starts one step off the right edge and slides in.
    let points: Vec<Point<Pixels>> = history
        .iter()
        .rev()
        .enumerate()
        .map(|(k, v)| {
            let x = bounds.right() - px((k as f32 - (1.0 - t)) * step);
            let y = bottom - px((v / max).clamp(0.0, 1.0) as f32 * plot);
            point(x, y)
        })
        .collect();
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        let mut area = PathBuilder::fill();
        area.move_to(point(points[0].x, bottom));
        for p in &points {
            area.line_to(*p);
        }
        area.line_to(point(points[points.len() - 1].x, bottom));
        area.close();
        if let Ok(path) = area.build() {
            window.paint_path(path, color.opacity(0.2));
        }
        let mut line = stroke(2.0, LineCap::Round);
        line.move_to(points[0]);
        for p in &points[1..] {
            line.line_to(*p);
        }
        if let Ok(path) = line.build() {
            window.paint_path(path, color);
        }
    });
}

pub fn fmt(v: f64) -> String {
    if v.abs() >= 100.0 || (v - v.round()).abs() < 0.05 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

/// Leading number of a token: "68%" -> 68, "3.36GB" -> 3.36.
fn number(token: &str) -> Option<f64> {
    let end = token
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))
        .unwrap_or(token.len());
    token[..end].parse().ok()
}

/// One output line: every number on it. Several lines: the first number of each.
pub fn numbers(out: &str) -> Vec<f64> {
    let lines: Vec<&str> = out.lines().filter(|l| !l.trim().is_empty()).collect();
    match lines.as_slice() {
        [line] => line.split_whitespace().filter_map(number).collect(),
        lines => lines
            .iter()
            .filter_map(|l| l.split_whitespace().find_map(number))
            .collect(),
    }
}

/// Cells per output line: by `delimiter`, else tabs, else ": " (rows) or whitespace (table).
pub fn rows(out: &str, cfg: &WidgetConfig) -> Vec<Vec<String>> {
    let cells = |parts: &mut dyn Iterator<Item = &str>| parts.map(|c| c.trim().to_string()).collect();
    out.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            if let Some(delimiter) = cfg.delimiter.as_deref().filter(|d| !d.is_empty()) {
                cells(&mut line.split(delimiter))
            } else if line.contains('\t') {
                cells(&mut line.split('\t'))
            } else if cfg.view == View::Table {
                let limit = if cfg.columns.is_empty() { usize::MAX } else { cfg.columns.len() };
                let mut rest = line.trim();
                let mut out = vec![];
                while out.len() + 1 < limit
                    && let Some((head, tail)) = rest.split_once(char::is_whitespace)
                {
                    out.push(head.to_string());
                    rest = tail.trim_start();
                }
                out.push(rest.to_string());
                out
            } else if let Some((label, value)) = line.split_once(": ") {
                vec![label.trim().to_string(), value.trim().to_string()]
            } else {
                vec![line.trim().to_string()]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "snapshot")]
    #[gpui::test]
    fn shared_readings_reach_live_and_late_widgets(cx: &mut gpui::TestAppContext) {
        let config = crate::config::parse(r#"
            [[source]]
            id = "once"
            command = "echo 42"
            interval = 0
            [[panel]]
            [[panel.widget]]
            view = "chart"
            source = "once"
        "#).unwrap();
        let cfg = &config.panels[0].widgets[0];
        let (first, source) = cx.update(|cx| {
            cx.set_global(crate::source::Sources::default());
            let first = cx.new(|cx| Widget::new(cfg.clone(), cx));
            let source = Source::acquire(cfg.input.clone(), cx);
            (first, source)
        });
        // Inject one event without depending on the test scheduler running a real shell.
        source.update(cx, |source, cx| source.publish(Ok("42".into()), cx));
        cx.update(|cx| {
            let late = cx.new(|cx| Widget::new(cfg.clone(), cx));
            for widget in [&first, &late] {
                assert_eq!(widget.read(cx).history, [42.0]);
            }
        });
    }

    #[cfg(feature = "snapshot")]
    #[gpui::test]
    fn a_missing_field_does_not_interrupt_another_chart(cx: &mut gpui::TestAppContext) {
        let config = crate::config::parse(r#"
            [[source]]
            id = "sync"
            command = "true"
            format = "jsonl"
            stream = true
            [[panel]]
            [[panel.widget]]
            view = "chart"
            source = "sync"
            field = "rate"
            [[panel.widget]]
            view = "chart"
            source = "sync"
            field = "done"
        "#).unwrap();
        let widgets = &config.panels[0].widgets;
        let (rate, done, source) = cx.update(|cx| {
            cx.set_global(crate::source::Sources::default());
            let rate = cx.new(|cx| Widget::new(widgets[0].clone(), cx));
            let done = cx.new(|cx| Widget::new(widgets[1].clone(), cx));
            let source = Source::acquire(widgets[0].input.clone(), cx);
            (rate, done, source)
        });
        source.update(cx, |s, cx| s.publish(Ok(r#"{"rate":3}"#.into()), cx));
        cx.update(|cx| {
            assert_eq!(rate.read(cx).history, [3.0]);
            assert!(done.read(cx).error.is_some());
        });
        source.update(cx, |s, cx| s.publish(Ok(r#"{"rate":4,"done":7}"#.into()), cx));
        cx.update(|cx| {
            assert_eq!(rate.read(cx).history, [3.0, 4.0]);
            assert_eq!(done.read(cx).history, [7.0]);
            assert!(done.read(cx).error.is_none());
        });
    }

    #[test]
    fn numbers_from_one_line_or_many() {
        assert_eq!(numbers("23.5 26 45%\n"), vec![23.5, 26.0, 45.0]);
        assert_eq!(numbers("App 3.36 GB\nWired: 3.72GB\n\nfree -1\n"), vec![3.36, 3.72, -1.0]);
        assert!(numbers("no digits here").is_empty());
    }

    #[test]
    fn rows_split_by_delimiter_tab_colon_or_whitespace() {
        let mut cfg = WidgetConfig::default();
        assert_eq!(rows("Swap: 13.82 GB\nlone", &cfg), vec![vec!["Swap", "13.82 GB"], vec!["lone"]]);
        assert_eq!(rows("Zed\t742 MB", &cfg), vec![vec!["Zed", "742 MB"]]);
        cfg.delimiter = Some("|".into());
        assert_eq!(rows("a | b | c", &cfg), vec![vec!["a", "b", "c"]]);
        cfg.delimiter = None;
        cfg.view = View::Table;
        cfg.columns = vec!["PID".into(), "Command".into()];
        assert_eq!(rows("42   Google Chrome Helper", &cfg), vec![vec!["42", "Google Chrome Helper"]]);
    }

    #[test]
    fn fmt_drops_noise() {
        assert_eq!(fmt(85.0), "85");
        assert_eq!(fmt(3.36), "3.4");
        assert_eq!(fmt(1023.5), "1024");
    }
}
