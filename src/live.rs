//! Panels that have no persistent config index and never start shell sources.
use crate::{
    config::{Format, View, WidgetConfig},
    runner::Reading,
    source::Source,
    theme::Theme,
    widget::Widget,
};
use gpui::{
    App, Bounds, Context, Entity, MouseButton, Window, WindowBounds, WindowKind, WindowOptions,
    div, point, prelude::*, px, size,
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub view: View,
    pub title: String,
    pub width: f32,
    pub height: f32,
    pub format: Format,
    pub field: Option<String>,
    pub samples: usize,
    pub unit: String,
    pub max: Option<f64>,
    pub theme: String,
    #[serde(skip)]
    pub close_after: Option<Duration>,
}
impl Spec {
    pub fn new(view: View) -> Self {
        Self {
            view,
            title: format!("{view:?}"),
            width: 336.,
            height: match view {
                View::Chart | View::Bar => 180.,
                _ => 292.,
            },
            format: Format::Text,
            field: None,
            samples: if view == View::Text { 12 } else { 60 },
            unit: String::new(),
            max: None,
            theme: "dark".into(),
            close_after: None,
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if !(240.0..=1800.).contains(&self.width) || !(144.0..=1200.).contains(&self.height) {
            return Err("width must be 240–1800 and height 144–1200".into());
        }
        if !matches!(self.theme.as_str(), "light" | "dark" | "system") {
            return Err("expected dark, light or system theme".into());
        }
        if self.format == Format::Json || self.field.as_ref().is_some_and(|k| k.len() > 256) {
            return Err("use text or jsonl with a field up to 256 bytes".into());
        }
        let limit = if self.view == View::Text { 200 } else { 10_000 };
        if !(1..=limit).contains(&self.samples) || self.view == View::Chart && self.samples < 2 {
            return Err(format!("invalid sample count (maximum {limit})"));
        }
        if self.title.trim().is_empty() || self.title.len() > 256 || self.unit.len() > 64 {
            return Err("use a short title and unit".into());
        }
        if self.max.is_some_and(|m| !m.is_finite() || m <= 0.) {
            return Err("max must be positive and finite".into());
        }
        if (self.format != Format::Text) != self.field.is_some()
            || self.field.as_ref().is_some_and(|k| k.trim().is_empty())
        {
            return Err("use --format jsonl and --field KEY together".into());
        }
        Ok(())
    }
}

pub enum Event {
    Data(Reading),
    End,
}

#[derive(Default)]
struct Tail {
    lines: VecDeque<String>,
    bytes: usize,
}
impl Tail {
    fn push(&mut self, line: String, limit: usize) -> String {
        self.bytes += line.len();
        self.lines.push_back(line);
        while self.lines.len() > limit || (self.bytes > crate::cli::LIMIT && self.lines.len() > 1) {
            self.bytes -= self.lines.pop_front().unwrap().len();
        }
        self.lines
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub struct Live {
    spec: Spec,
    source: Entity<Source>,
    widget: Entity<Widget>,
    tail: Tail,
    status: String,
    choices: Vec<String>,
    selection: Option<usize>,
    session: Option<u64>,
    count: u64,
    compact: bool,
    pinned: bool,
    received: bool,
    ended: Option<Instant>,
}

impl Live {
    pub fn new(spec: Spec, cx: &mut Context<Self>) -> Self {
        let mut cfg = WidgetConfig {
            view: spec.view,
            field: spec.field.clone(),
            unit: spec.unit.clone(),
            max: spec.max,
            samples: spec.samples,
            height: (spec.height - 112.).max(32.),
            label: Some(spec.field.clone().unwrap_or_else(|| "Latest".into())),
            ..Default::default()
        };
        cfg.input.stream = true;
        let source = Source::external(spec.format, cx);
        let widget = cx.new(|cx| Widget::attach(cfg, source.clone(), cx));
        Self {
            spec,
            source,
            widget,
            tail: Tail::default(),
            status: "Waiting for input".into(),
            choices: vec![],
            selection: None,
            session: None,
            count: 0,
            compact: false,
            pinned: false,
            received: false,
            ended: None,
        }
    }
    pub fn publisher(&mut self, session: u64, choices: Vec<String>) {
        self.session = Some(session);
        self.choices = choices;
    }

    pub fn ingest(
        &mut self,
        text: String,
        append: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if matches!(
            self.spec.view,
            View::Chart | View::Bar | View::Gauge | View::Ring
        ) && !crate::widget::numbers(&text)
            .first()
            .is_some_and(|n| n.is_finite())
        {
            return Err("numeric view requires a finite reading".into());
        }
        if !append {
            self.tail = Tail::default();
            self.widget.update(cx, |widget, _| widget.reset_history());
        }
        self.event(Event::Data(Ok(text)), cx);
        Ok(())
    }

    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({"ok":true,"status":self.status,"choice":self.selection,"pinned":self.pinned,"readings":self.count})
    }

    pub fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.status = "Publisher disconnected".into();
        self.choices.clear();
        self.ended = Some(Instant::now());
        cx.notify();
    }

    pub fn event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Data(mut line) => {
                self.received = true;
                self.count += 1;
                self.status = "Live".into();
                if matches!(self.spec.view, View::Text | View::Rows | View::Table)
                    && self.spec.format == Format::Text
                {
                    line = line.map(|s| self.tail.push(s, self.spec.samples));
                }
                if let Err(error) = &line {
                    eprintln!("telltale: {error}");
                }
                self.source.update(cx, |s, cx| s.publish(line, cx));
            }
            Event::End => {
                self.ended = Some(Instant::now());
                self.status = if self.received {
                    "Input ended"
                } else {
                    "No data received"
                }
                .into();
            }
        }
        cx.notify();
    }
}

impl Render for Live {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = cx.global::<Theme>().clone();
        let control = |id: &'static str, text: &'static str| {
            div()
                .id(id)
                .flex_none()
                .px(px(7.))
                .py(px(4.))
                .rounded(px(5.))
                .cursor_pointer()
                .text_color(th.muted)
                .hover(|s| s.bg(th.hover).text_color(th.fg))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(text)
        };
        let header = div()
            .h(px(38.))
            .flex_none()
            .flex()
            .items_center()
            .px(px(10.))
            .gap(px(4.))
            .border_b_1()
            .border_color(th.border)
            .on_mouse_down(MouseButton::Left, |_, win, _| win.start_window_move())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(self.spec.title.clone()),
            )
            .child(
                control("pin", if self.pinned { "Unpin" } else { "Pin" }).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.pinned = !this.pinned;
                        cx.notify()
                    },
                )),
            )
            .child(
                control("compact", if self.compact { "Expand" } else { "Fold" }).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.compact = !this.compact;
                        let height = if this.compact { 66.0 } else { this.spec.height };
                        window.resize(size(window.viewport_size().width, px(height)));
                        cx.notify();
                    }),
                ),
            )
            .child(control("close", "Close").on_click(|_, win, _| win.remove_window()));
        let dot = if self.ended.is_some() {
            th.muted
        } else if self.received {
            th.good
        } else {
            th.warn
        };
        let footer = div()
            .flex()
            .items_center()
            .flex_none()
            .px(px(12.))
            .gap(px(7.))
            .h(px(28.))
            .text_size(px(11.))
            .text_color(th.muted)
            .child(div().size(px(6.)).rounded_full().bg(dot))
            .child(div().flex_1().min_w_0().truncate().child(
                if self.compact && self.spec.view == View::Text {
                    self.widget
                        .read(cx)
                        .first_line()
                        .unwrap_or(&self.status)
                        .to_owned()
                } else {
                    self.status.clone()
                },
            ))
            .children(self.session.map(|id| format!("· Session {}", id + 1)));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(th.bg)
            .text_color(th.fg)
            .font_family(th.font.clone())
            .text_size(px(12.))
            .line_height(px(16.))
            .child(header)
            .when(!self.compact, |root| {
                root.child(
                    div()
                        .id("body")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .py(px(6.))
                        .when(self.received, |d| d.child(self.widget.clone())),
                )
            })
            .when(!self.compact && !self.choices.is_empty(), |root| {
                root.child(div().flex().flex_wrap().px(px(10.)).gap(px(4.)).children(
                    self.choices.iter().enumerate().map(|(i, label)| {
                        div()
                            .id(("choice", i))
                            .rounded(px(5.))
                            .px(px(8.))
                            .py(px(5.))
                            .bg(if self.selection == Some(i) {
                                th.accent
                            } else {
                                th.raised
                            })
                            .when(self.selection.is_none(), |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(th.hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.selection.is_none() {
                                            this.selection = Some(i);
                                            cx.notify();
                                        }
                                    }))
                            })
                            .child(label.clone())
                    }),
                ))
            })
            .child(footer)
    }
}

pub fn options(spec: &Spec, index: usize, cx: &App) -> WindowOptions {
    let screen = cx
        .active_display()
        .or_else(|| cx.primary_display())
        .map(|s| s.bounds())
        .unwrap_or_default();
    let width = px(spec.width).min(screen.size.width.max(px(240.)));
    let height = px(spec.height).min((screen.size.height - px(70.)).max(px(144.)));
    let x = (screen.right() - (width + px(16.)) * (index + 1) as f32).max(screen.left());
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(x, screen.top() + px(48.)),
            size(width, height),
        ))),
        titlebar: None,
        kind: WindowKind::PopUp,
        focus: false,
        is_resizable: false,
        ..Default::default()
    }
}

pub fn start(spec: Spec, rx: smol::channel::Receiver<Event>) {
    gpui_platform::application().run(move |cx| {
        let dark = matches!(
            cx.window_appearance(),
            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
        );
        let theme = crate::config::ThemeConfig {
            mode: spec.theme.clone(),
            ..Default::default()
        };
        cx.set_global(Theme::new(&theme, dark));
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let delay = spec.close_after;
        let opening = cx.open_window(options(&spec, 0, cx), move |_, cx| {
            cx.new(|cx| Live::new(spec, cx))
        });
        cx.spawn(async move |cx| {
            let handle = match opening.await {
                Ok(w) => w,
                Err(e) => {
                    eprintln!("telltale: {e}");
                    cx.update(|cx| cx.quit());
                    return;
                }
            };
            while let Ok(first) = rx.recv().await {
                let mut end = false;
                let batch = std::iter::once(first)
                    .chain(std::iter::from_fn(|| rx.try_recv().ok()))
                    .take(64);
                if handle
                    .update(cx, |panel, _, cx| {
                        for event in batch {
                            end = matches!(event, Event::End);
                            panel.event(event, cx);
                            if end {
                                break;
                            }
                        }
                    })
                    .is_err()
                {
                    return;
                }
                if end {
                    break;
                }
                smol::future::yield_now().await;
            }
            if let Some(delay) = delay {
                smol::Timer::after(delay).await;
                loop {
                    let pinned = handle
                        .update(cx, |panel, window, _| {
                            if !panel.pinned {
                                window.remove_window()
                            }
                            panel.pinned
                        })
                        .unwrap_or(false);
                    if !pinned {
                        break;
                    }
                    smol::Timer::after(Duration::from_millis(200)).await;
                }
            }
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_tail_caps_lines_and_bytes() {
        let mut tail = Tail::default();
        tail.push("one".into(), 2);
        tail.push("two".into(), 2);
        assert_eq!(tail.push("three".into(), 2), "two\nthree");
        tail.push("X".repeat(crate::cli::LIMIT), 2);
        assert_eq!(tail.lines.len(), 1);
    }
}
