//! A panel is one window: a header and a grid of widgets.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, Context, Entity, FontWeight, MouseButton, Window, canvas, div,
    prelude::*, px, size,
};

use crate::{
    AppState,
    config::PanelConfig,
    theme::{PAD, TEXT, TEXT_XS, Theme},
    widget::Widget,
};

pub struct Panel {
    /// Position in the config's panel list.
    index: usize,
    cfg: PanelConfig,
    widgets: Vec<Entity<Widget>>,
}

impl Panel {
    pub fn new(index: usize, cfg: PanelConfig, cx: &mut Context<Self>) -> Self {
        let mut panel = Self { index, cfg: PanelConfig::default(), widgets: vec![] };
        panel.set_config(cfg, cx);
        panel
    }

    /// Widgets whose config did not change keep running, with their history.
    pub fn set_config(&mut self, cfg: PanelConfig, cx: &mut Context<Self>) {
        self.widgets = cfg
            .widgets
            .iter()
            .enumerate()
            .map(|(i, widget)| match self.widgets.get(i) {
                Some(old) if self.cfg.widgets.get(i) == Some(widget) => old.clone(),
                _ => cx.new(|cx| Widget::new(widget.clone(), cx)),
            })
            .collect();
        self.cfg = cfg;
        cx.notify();
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = cx.global::<Theme>().clone();
        let error = cx.global::<AppState>().error.clone();
        let columns = self.cfg.columns.max(1);
        let width = px(self.cfg.width);
        let fixed_height = self.cfg.height.map(px);
        let tallest = window
            .display(cx)
            .map_or(px(900.0), |display| display.bounds().size.height - px(80.0));

        let index = self.index;
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .h(px(22.0))
                .px(px(8.0))
                .rounded(px(th.radius * 0.75))
                .flex()
                .items_center()
                .text_size(px(TEXT_XS))
                .text_color(th.muted)
                .hover(|style| style.bg(th.hover).text_color(th.fg))
                .active(|style| style.opacity(0.7))
                .cursor_pointer()
                // Keep the press from starting a window drag.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(label)
        };
        let header = div()
            .h(px(36.0))
            .flex_none()
            .px(px(PAD))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.cfg.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .child(button("edit", "Edit").on_click(move |_, _, cx| {
                        crate::open_settings(crate::settings::Page::Panel(index), cx)
                    }))
                    .child(button("ask", "Ask").on_click(|_, _, cx| crate::open_chat(cx))),
            );

        let grid = div().grid().grid_cols(columns).children(
            self.widgets.iter().zip(&self.cfg.widgets).enumerate().map(|(i, (widget, cfg))| {
                // Widgets arrive top to bottom, 30ms apart, capped so long panels don't drag.
                let delay = 30.0 * i.min(8) as f32;
                let total = delay + 240.0;
                div()
                    .col_span(cfg.span.clamp(1, columns))
                    .min_w_0()
                    .child(widget.clone())
                    .with_animation(
                        ("enter", i),
                        Animation::new(Duration::from_millis(total as u64)),
                        move |el, t| {
                            let u = ((t * total - delay) / 240.0).clamp(0.0, 1.0);
                            let eased = 1.0 - (1.0 - u).powi(4);
                            el.opacity(eased).relative().top(px((1.0 - eased) * 6.0))
                        },
                    )
            }),
        );

        // Zero-height marker after the content: its position is the height the
        // window needs, so the window hugs its widgets.
        let fit = canvas(
            move |bounds, window, _| {
                let want = size(width, fixed_height.unwrap_or(bounds.bottom()).min(tallest));
                let have = window.viewport_size();
                if (want.width - have.width).abs() > px(0.5)
                    || (want.height - have.height).abs() > px(0.5)
                {
                    window.resize(want);
                }
            },
            |_, _, _, _| {},
        )
        .h(px(0.0));

        let content = div()
            .id("content")
            .flex()
            .flex_col()
            .children(error.map(|error| {
                div()
                    .px(px(PAD))
                    .py(px(6.0))
                    .text_size(px(TEXT_XS))
                    .text_color(th.bad)
                    .child(error)
            }))
            .child(grid)
            .child(div().h(px(8.0)));

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(th.bg.opacity(th.opacity))
            .text_color(th.fg)
            .font_family(th.font.clone())
            .text_size(px(TEXT))
            .line_height(px(16.0))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(header)
            .child(if fixed_height.is_some() {
                content.flex_1().overflow_y_scroll().child(fit)
            } else {
                content.child(fit)
            })
    }
}
