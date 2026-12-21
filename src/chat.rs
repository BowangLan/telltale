//! Assistant window: describe a view, and the local `claude` or `codex` CLI
//! edits the config file. The app hot-reloads the result.

use std::{f32::consts::TAU, path::PathBuf, process::Stdio, time::Duration};

use gpui::{
    Animation, AnimationExt as _, Context, Entity, FocusHandle, Focusable, FontWeight,
    MouseButton, ScrollHandle, SharedString, Task, Window, div, prelude::*, px, relative,
};
use smol::{io::AsyncWriteExt, process::Command};

use crate::{
    AppState,
    text_input::{Submit, TextInput},
    theme::{PAD, TEXT_XS, Theme},
};

const GUIDE: &str = include_str!("../README.md");

pub struct Chat {
    input: Entity<TextInput>,
    /// (from the user, text)
    messages: Vec<(bool, SharedString)>,
    busy: bool,
    codex: bool,
    scroll: ScrollHandle,
    _task: Option<Task<()>>,
}

impl Chat {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            input: cx.new(|cx| TextInput::new("Describe a view to add or change…", cx)),
            messages: vec![],
            busy: false,
            codex: cx.global::<AppState>().config.agent.default == "codex",
            scroll: ScrollHandle::new(),
            _task: None,
        }
    }

    fn submit(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let text = self.input.update(cx, |input, cx| input.take(window, cx));
        if text.trim().is_empty() {
            return;
        }
        let state = cx.global::<AppState>();
        let agent = &state.config.agent;
        let argv = if self.codex { agent.codex.clone() } else { agent.claude.clone() };
        let path = state.path.clone();
        let prompt = prompt(&self.messages, &text, &path);
        self.messages.push((true, text.into()));
        self.busy = true;
        self.scroll.scroll_to_bottom();
        cx.notify();

        self._task = Some(cx.spawn(async move |this, cx| {
            let reply = ask(argv, path, prompt).await;
            cx.update(crate::reload);
            this.update(cx, |this, cx| {
                let config_error = cx.global::<AppState>().error.clone();
                let mut text = reply.unwrap_or_else(|error| error);
                if let Some(error) = config_error {
                    text = format!("{text}\n\nThe config no longer loads, so the dashboard is unchanged: {error}");
                }
                this.messages.push((false, text.into()));
                this.busy = false;
                this.scroll.scroll_to_bottom();
                cx.notify();
            })
            .ok();
        }));
    }
}

fn prompt(history: &[(bool, SharedString)], request: &str, path: &std::path::Path) -> String {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let mut conversation = String::new();
    for (user, text) in history.iter().rev().take(8).rev() {
        conversation += &format!("{}: {text}\n", if *user { "User" } else { "Assistant" });
    }
    format!(
        "You are the assistant inside Telltale, a macOS desktop dashboard that visualizes the \
output of CLI commands. Fulfil the request by editing `{file}` in the current directory. The \
app reloads the file when it changes.\n\
- Run each shell command you add first and check that its output fits the view.\n\
- Commands must only read state, finish quickly, and be safe to repeat every few seconds.\n\
- Leave existing panels and widgets alone unless the request is about them.\n\
- Reply with one or two plain sentences saying what changed. No markdown.\n\n\
<reference>\n{GUIDE}\n</reference>\n\n\
<conversation>\n{conversation}</conversation>\n\n\
Request: {request}\n"
    )
}

async fn ask(argv: Vec<String>, config: PathBuf, prompt: String) -> Result<String, String> {
    let (program, args) = argv.split_first().ok_or("The agent command in the config is empty.")?;
    // Apps launched from Finder get a bare PATH; add where CLIs usually live.
    let home = std::env::var("HOME").unwrap_or_default();
    let path = format!(
        "{home}/.local/bin:/opt/homebrew/bin:/usr/local/bin:{}",
        std::env::var("PATH").unwrap_or_default()
    );
    let mut child = Command::new(program)
        .args(args)
        .current_dir(config.parent().unwrap_or(&config))
        .env("PATH", path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("Could not start `{program}`: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(prompt.as_bytes()).await.map_err(|e| e.to_string())?;
    }
    let out = child.output().await.map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && !stdout.is_empty() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let detail = stderr.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or(&stdout);
    Err(format!("`{program}` failed ({}): {detail}", out.status))
}

impl Focusable for Chat {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for Chat {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = cx.global::<Theme>().clone();
        let radius = px(th.radius);

        let provider = |name: &'static str, codex: bool, cx: &mut Context<Self>| {
            let selected = self.codex == codex;
            div()
                .id(name)
                .h(px(22.0))
                .px(px(8.0))
                .rounded(px(th.radius * 0.75))
                .flex()
                .items_center()
                .text_size(px(TEXT_XS))
                .cursor_pointer()
                .when(selected, |el| el.bg(th.accent.opacity(0.12)))
                .when(!selected, |el| el.text_color(th.muted).hover(|style| style.text_color(th.fg)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.codex = codex;
                    cx.notify();
                }))
                .child(name)
        };

        let header = div()
            .h(px(38.0))
            .flex_none()
            .pl(px(78.0)) // clear of the traffic lights
            .pr(px(PAD))
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(th.border)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Assistant"))
            .child(
                div()
                    .flex()
                    .gap(px(2.0))
                    .child(provider("Claude", false, cx))
                    .child(provider("Codex", true, cx)),
            );

        let bubbles = self.messages.iter().enumerate().map(|(i, (user, text))| {
            let bubble = div()
                .max_w(relative(0.86))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(radius)
                .child(text.clone());
            div()
                .flex()
                .when(*user, |row| row.justify_end())
                .child(if *user {
                    bubble.bg(th.fg).text_color(th.bg)
                } else {
                    bubble.bg(th.raised)
                })
                .with_animation(
                    ("message", i),
                    Animation::new(Duration::from_millis(200)),
                    |el, t| {
                        let eased = 1.0 - (1.0 - t).powi(4);
                        el.opacity(eased).relative().top(px((1.0 - eased) * 6.0))
                    },
                )
        });

        let thinking = div().flex().child(
            div()
                .h(px(30.0))
                .px(px(10.0))
                .rounded(radius)
                .bg(th.raised)
                .flex()
                .items_center()
                .gap(px(4.0))
                .children((0..3usize).map(|dot| {
                    div().size(px(5.0)).rounded_full().bg(th.muted).with_animation(
                        ("dot", dot),
                        Animation::new(Duration::from_millis(1000)).repeat(),
                        move |el, t| {
                            let wave = ((t - dot as f32 * 0.15) * TAU).sin().max(0.0);
                            el.opacity(0.3 + 0.7 * wave)
                        },
                    )
                })),
        );

        let empty = div()
            .flex_1()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(6.0))
            .text_color(th.muted)
            .child(div().text_color(th.fg).child("Describe a view and it lands on your dashboard."))
            .child("“Add a ring showing battery charge to the System panel”")
            .child("“New floating panel listing my 5 largest Downloads”")
            .child("“Switch to a light theme with a green accent”");

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(th.bg)
            .text_color(th.fg)
            .font_family(th.font.clone())
            .text_size(px(13.0))
            .line_height(px(18.0))
            .on_action(cx.listener(Self::submit))
            .child(header)
            .child(
                div()
                    .id("messages")
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(px(PAD))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .when(self.messages.is_empty(), |list| list.child(empty))
                    .children(bubbles)
                    .when(self.busy, |list| list.child(thinking)),
            )
            .child(
                div().flex_none().p(px(PAD)).child(
                    div()
                        .h(px(36.0))
                        .px(px(10.0))
                        .rounded(radius)
                        .border_1()
                        .border_color(th.border)
                        .bg(th.raised)
                        .flex()
                        .items_center()
                        .child(self.input.clone()),
                ),
            )
    }
}
