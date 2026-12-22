//! Settings window. Edits the config file in place with `toml_edit`, so the
//! comments and layout of a hand-written file survive, then reloads.
//! Toggles and choices save on click; text fields on Enter or when they lose focus.

mod gallery;

use std::collections::HashMap;

use gpui::{
    AnyElement, App, Context, Entity, Focusable, FontWeight, Hsla, MouseButton, PromptLevel, ScrollHandle,
    SharedString, Subscription, Window, div, prelude::*, px,
};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, TableLike, Value};

use crate::{
    AppState,
    config::{self, View},
    text_input::{Submit, TextInput},
    theme::{PAD, TEXT, TEXT_XS, Theme, hex},
};

/// Which table of the config file a key lives in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Scope {
    Theme,
    Colors,
    Agent,
    Source(usize),
    Panel(usize),
    Widget(usize, usize),
}

type Field = (Scope, &'static str);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    General,
    Templates,
    Sources,
    Panel(usize),
}

/// How a text field's contents become a TOML value.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Text,
    /// Multi-line, monospace, kept exactly as typed.
    Code,
    Number,
    Whole,
    Color,
    /// Comma-separated colors.
    Colors,
    /// Comma-separated strings.
    List,
    /// Space-separated command arguments.
    Words,
    /// Two comma-separated numbers.
    Pair,
}

const VIEWS: [(&str, &str); 7] = [
    ("Rows", "rows"),
    ("Table", "table"),
    ("Bar", "bar"),
    ("Ring", "ring"),
    ("Gauge", "gauge"),
    ("Chart", "chart"),
    ("Text", "text"),
];

const TOKENS: [(&str, &str); 10] = [
    ("Background", "background"),
    ("Raised", "raised"),
    ("Foreground", "foreground"),
    ("Muted", "muted"),
    ("Border", "border"),
    ("Track", "track"),
    ("Hover", "hover"),
    ("Good", "good"),
    ("Warn", "warn"),
    ("Bad", "bad"),
];

// ── Editing the file ─────────────────────────────────────────────────────

const UNEDITABLE: &str = "This part of the config is written in a form Settings can't edit; change it in the file.";

fn panels(root: &mut Table) -> Option<&mut ArrayOfTables> {
    root.get_mut("panel")?.as_array_of_tables_mut()
}

fn widgets(panel: &mut Table) -> Option<&mut ArrayOfTables> {
    panel.get_mut("widget")?.as_array_of_tables_mut()
}

fn section<'a>(table: &'a mut dyn TableLike, key: &str) -> Option<&'a mut dyn TableLike> {
    table.entry(key).or_insert(toml_edit::table()).as_table_like_mut()
}

fn table(doc: &mut DocumentMut, scope: Scope) -> Option<&mut dyn TableLike> {
    let root = doc.as_table_mut();
    match scope {
        Scope::Theme => section(root, "theme"),
        Scope::Agent => section(root, "agent"),
        Scope::Source(i) => Some(root.get_mut("source")?.as_array_of_tables_mut()?.get_mut(i)?),
        Scope::Colors => section(section(root, "theme")?, "colors"),
        Scope::Panel(i) => Some(panels(root)?.get_mut(i)?),
        Scope::Widget(i, j) => Some(widgets(panels(root)?.get_mut(i)?)?.get_mut(j)?),
    }
}

/// Sets `key`, or removes it so the default applies. A replaced value keeps
/// its trailing comment.
fn set(doc: &mut DocumentMut, scope: Scope, key: &str, value: Option<Value>) -> Result<(), String> {
    let table = table(doc, scope).ok_or(UNEDITABLE)?;
    let Some(mut value) = value else {
        table.remove(key);
        return Ok(());
    };
    if let Some(Item::Value(old)) = table.get_mut(key) {
        *value.decor_mut() = old.decor().clone();
        *old = value;
    } else {
        table.insert(key, Item::Value(value));
    }
    Ok(())
}

fn starter_widget() -> Table {
    let mut widget = Table::new();
    widget.insert("view", toml_edit::value("text"));
    widget.insert("command", toml_edit::value("date"));
    widget
}

/// Appends a panel with one widget; returns its index.
fn add_panel(doc: &mut DocumentMut) -> Result<usize, String> {
    let root = doc.as_table_mut();
    let list = root
        .entry("panel")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or(UNEDITABLE)?;
    let mut panel = Table::new();
    panel.insert("title", toml_edit::value(format!("Panel {}", list.len() + 1)));
    let mut widget = ArrayOfTables::new();
    widget.push(starter_widget());
    panel.insert("widget", Item::ArrayOfTables(widget));
    list.push(panel);
    Ok(list.len() - 1)
}

/// Appends a widget to panel `i`; returns its index.
fn add_widget(doc: &mut DocumentMut, i: usize) -> Result<usize, String> {
    let panel = panels(doc.as_table_mut()).and_then(|list| list.get_mut(i)).ok_or(UNEDITABLE)?;
    let list = panel
        .entry("widget")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or(UNEDITABLE)?;
    list.push(starter_widget());
    Ok(list.len() - 1)
}

fn remove(doc: &mut DocumentMut, scope: Scope) -> Result<(), String> {
    let root = doc.as_table_mut();
    let (list, index) = match scope {
        Scope::Panel(i) => (panels(root), i),
        Scope::Widget(i, j) => (panels(root).and_then(|list| list.get_mut(i)).and_then(widgets), j),
        _ => (None, 0),
    };
    let list = list.filter(|list| index < list.len()).ok_or(UNEDITABLE)?;
    list.remove(index);
    Ok(())
}

/// Applies `edit` to the config text. Refuses a result that no longer loads,
/// unless the file was already broken.
fn apply<T>(text: &str, edit: impl FnOnce(&mut DocumentMut) -> Result<T, String>) -> Result<(String, T), String> {
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let out = edit(&mut doc)?;
    let new = doc.to_string();
    if let Err(error) = config::parse(&new)
        && config::parse(text).is_ok()
    {
        return Err(error);
    }
    Ok((new, out))
}

/// Edits the config file and reloads the dashboard.
fn write<T>(cx: &mut App, edit: impl FnOnce(&mut DocumentMut) -> Result<T, String>) -> Result<T, String> {
    write_text(cx, |text| apply(text, edit))
}

fn write_text<T>(cx: &mut App, edit: impl FnOnce(&str) -> Result<(String, T), String>) -> Result<T, String> {
    let path = cx.global::<AppState>().path.clone();
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let (new, out) = edit(&text)?;
    // Write beside the real file and rename over it, so a crash never leaves
    // half a config, and a symlinked config stays a symlink.
    let real = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
    let tmp = real.with_extension("toml.tmp");
    std::fs::write(&tmp, new)
        .and_then(|_| std::fs::rename(&tmp, &real))
        .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    crate::reload(cx);
    Ok(out)
}

pub(crate) fn save_positions(cx: &mut App, positions: &[(usize, f32, f32)]) -> Result<(), String> {
    let expected = cx.global::<AppState>().config.panels.clone();
    write(cx, |doc| {
        if config::parse(&doc.to_string())?.panels != expected {
            return Err("Panels changed on disk. Reload before saving positions.".into());
        }
        for &(i, x, y) in positions {
            set(doc, Scope::Panel(i), "x", Some(f64::from(x).into()))?;
            set(doc, Scope::Panel(i), "y", Some(f64::from(y).into()))?;
        }
        Ok(())
    })
}

fn to_value(kind: Kind, text: &str) -> Result<Option<Value>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let number = |s: &str| {
        s.trim().parse::<f64>().ok().filter(|n| n.is_finite()).ok_or(format!("“{}” is not a number.", s.trim()))
    };
    // Whole numbers are written as integers, as a person would.
    let numeric = |n: f64| if n.fract() == 0.0 && n.abs() < 1e15 { Value::from(n as i64) } else { Value::from(n) };
    let color = |s: &str| hex(s).map(|_| s.to_string()).ok_or(format!("“{s}” is not a color like #346bf1."));
    let items = || trimmed.split(',').map(str::trim).filter(|s| !s.is_empty());
    Ok(Some(match kind {
        Kind::Text | Kind::Code => Value::from(text),
        Kind::Number => numeric(number(trimmed)?),
        Kind::Whole => match trimmed.parse::<u16>() {
            Ok(n) if n > 0 => Value::from(i64::from(n)),
            _ => return Err(format!("“{trimmed}” is not a whole number from 1 to 65535.")),
        },
        Kind::Color => Value::from(color(trimmed)?),
        Kind::Colors => Value::Array(items().map(color).collect::<Result<_, _>>()?),
        Kind::List => Value::Array(items().collect()),
        Kind::Words => Value::Array(trimmed.split_whitespace().collect()),
        Kind::Pair => {
            let pair = items().map(number).collect::<Result<Vec<_>, _>>()?;
            if pair.len() != 2 {
                return Err("Enter two numbers, like 60, 85.".into());
            }
            Value::Array(pair.into_iter().map(numeric).collect())
        }
    }))
}

fn save(field: Field, kind: Kind, text: &str, cx: &mut App) -> Result<(), String> {
    let value = to_value(kind, text)?;
    write(cx, |doc| set(doc, field.0, field.1, value))
}

fn num(n: impl ToString) -> String {
    n.to_string()
}

fn opt(n: Option<impl ToString>) -> String {
    n.map(|n| n.to_string()).unwrap_or_default()
}

// ── The window ───────────────────────────────────────────────────────────

struct Input {
    entity: Entity<TextInput>,
    kind: Kind,
    /// The saved value the field last showed.
    current: String,
    _blur: Subscription,
}

pub struct Settings {
    page: Page,
    /// The expanded widget on a panel page.
    open: Option<usize>,
    template_inputs: HashMap<&'static str, Entity<TextInput>>,
    inputs: HashMap<Field, Input>,
    errors: HashMap<Field, SharedString>,
    /// Why the last add or delete failed.
    notice: Option<SharedString>,
    scroll: ScrollHandle,
}

fn consumers(config: &config::Config, id: &str) -> Vec<String> {
    let mut names = Vec::new();
    for panel in &config.panels {
        for w in panel.widgets.iter().filter(|w| w.source.as_deref() == Some(id)) {
            let name = w.title.as_ref().or(w.label.as_ref()).or(w.field.as_ref());
            names.push(format!("{} / {}", panel.title, name.map_or(view_name(w.view), String::as_str)));
        }
    }
    names
}

impl Settings {
    pub fn new(page: Page, cx: &mut Context<Self>) -> Self {
        // Closing the window with a field still being edited keeps the edit.
        cx.on_release(|this: &mut Self, cx| {
            for (field, input) in &this.inputs {
                let text = input.entity.read(cx).text().to_string();
                if text != input.current {
                    save(*field, input.kind, &text, cx).ok();
                }
            }
        })
        .detach();
        Self {
            page,
            open: None,
            template_inputs: HashMap::new(),
            inputs: HashMap::new(),
            errors: HashMap::new(),
            notice: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.commit_all(cx);
        if self.page != page {
            self.page = page;
            self.open = None;
            self.scroll.set_offset(Default::default());
        }
        cx.notify();
    }

    fn commit(&mut self, field: Field, cx: &mut Context<Self>) {
        let Some(input) = self.inputs.get(&field) else { return };
        let text = input.entity.read(cx).text().to_string();
        if text == input.current {
            return;
        }
        let result = save(field, input.kind, &text, cx);
        match result {
            Ok(()) => self.errors.remove(&field),
            Err(error) => self.errors.insert(field, error.into()),
        };
        cx.notify();
    }

    fn commit_all(&mut self, cx: &mut Context<Self>) {
        for field in self.inputs.keys().copied().collect::<Vec<_>>() {
            self.commit(field, cx);
        }
    }

    fn set_now(&mut self, field: Field, value: Value, cx: &mut Context<Self>) {
        match write(cx, |doc| set(doc, field.0, field.1, Some(value))) {
            Ok(()) => self.errors.remove(&field),
            Err(error) => self.errors.insert(field, error.into()),
        };
        cx.notify();
    }

    /// Adds or deletes a panel or widget. Indices shift, so per-field errors go.
    fn restructure<T>(
        &mut self,
        edit: impl FnOnce(&mut DocumentMut) -> Result<T, String>,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        self.commit_all(cx);
        self.errors.clear();
        let result = write(cx, edit);
        self.notice = result.as_ref().err().map(|e| e.clone().into());
        cx.notify();
        result.ok()
    }

    fn confirm_delete(&mut self, scope: Scope, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let what = if matches!(scope, Scope::Panel(_)) { "panel" } else { "widget" };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete the {what} “{name}”?"),
            Some("It is removed from the config file."),
            &["Delete", "Cancel"],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            this.update(cx, |this, cx| {
                if this.restructure(|doc| remove(doc, scope), cx).is_some() {
                    match scope {
                        Scope::Panel(i) if i > 0 => this.page = Page::Panel(i - 1),
                        Scope::Panel(_) => this.page = Page::General,
                        _ => this.open = None,
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    // ── Controls ──

    /// A text field bound to `field`. Shows `current` unless it is being edited.
    #[allow(clippy::too_many_arguments)]
    fn input(
        &mut self,
        field: Field,
        kind: Kind,
        current: String,
        placeholder: &str,
        swatches: Vec<Hsla>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = cx.global::<Theme>().clone();
        let input = self.inputs.entry(field).or_insert_with(|| {
            let entity = cx.new(|cx| {
                let input = TextInput::new(placeholder, cx);
                // Argument lists wrap too; a newline in them is just another separator.
                if matches!(kind, Kind::Code | Kind::Words) { input.multiline() } else { input }
            });
            let blur = cx.on_blur(&entity.focus_handle(cx), window, move |this, _, cx| this.commit(field, cx));
            Input { entity, kind, current: String::new(), _blur: blur }
        });
        let focused = input.entity.focus_handle(cx).is_focused(window);
        if !focused && (input.current != current || input.entity.read(cx).text() != current) {
            input.entity.update(cx, |entity, cx| entity.set_text(&current, cx));
        }
        input.current = current;
        let entity = input.entity.clone();
        let code = matches!(kind, Kind::Code | Kind::Words);

        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .id(SharedString::from(format!("{field:?}")))
                    .flex_1()
                    .min_w_0()
                    .min_h(px(28.0))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(th.radius * 0.75))
                    .border_1()
                    .border_color(if focused { th.accent } else { th.border })
                    .bg(th.bg)
                    .overflow_hidden()
                    .when(code, |el| el.font_family(th.mono.clone()).text_size(px(TEXT)).line_height(px(16.0)))
                    .on_action(cx.listener(move |this, _: &Submit, _, cx| this.commit(field, cx)))
                    .child(entity),
            )
            .children(swatches.into_iter().take(12).map(|color| {
                div().flex_none().size(px(16.0)).rounded(px(4.0)).border_1().border_color(th.border).bg(color)
            }))
            .into_any_element()
    }

    fn toggle(&self, field: Field, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let th = cx.global::<Theme>().clone();
        div()
            .id(SharedString::from(format!("{field:?}")))
            .w(px(32.0))
            .h(px(18.0))
            .p(px(2.0))
            .rounded_full()
            .bg(if on { th.accent } else { th.track })
            .flex()
            .when(on, |el| el.justify_end())
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.set_now(field, Value::from(!on), cx)))
            .child(div().size(px(14.0)).rounded_full().bg(gpui::white()))
            .into_any_element()
    }

    /// Segmented control writing the chosen string to `field`.
    fn choice(&self, field: Field, options: &[(&'static str, &'static str)], current: &str, cx: &mut Context<Self>) -> AnyElement {
        let th = cx.global::<Theme>().clone();
        div()
            .self_start()
            .flex()
            .flex_wrap()
            .gap(px(2.0))
            .p(px(2.0))
            .rounded(px(th.radius * 0.75))
            .bg(th.bg)
            .border_1()
            .border_color(th.border)
            .children(options.iter().map(|&(label, value)| {
                let selected = current == value;
                div()
                    .id(SharedString::from(format!("{field:?}.{value}")))
                    .h(px(22.0))
                    .px(px(10.0))
                    .rounded(px(th.radius * 0.5))
                    .flex()
                    .items_center()
                    .text_size(px(TEXT_XS))
                    .cursor_pointer()
                    .when(selected, |el| el.bg(th.accent.opacity(0.12)).text_color(th.fg))
                    .when(!selected, |el| el.text_color(th.muted).hover(|s| s.text_color(th.fg)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !selected {
                            this.set_now(field, Value::from(value), cx)
                        }
                    }))
                    .child(label)
            }))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn text_row(
        &mut self,
        label: &str,
        field: Field,
        kind: Kind,
        current: String,
        placeholder: &str,
        hint: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = cx.global::<Theme>().clone();
        let control = self.input(field, kind, current, placeholder, vec![], window, cx);
        self.row(&th, label, Some(field), hint, control)
    }

    /// A labelled row: control, then an optional hint, then any error for `field`.
    fn row(&self, th: &Theme, label: &str, field: Option<Field>, hint: &str, control: AnyElement) -> AnyElement {
        let error = field.and_then(|field| self.errors.get(&field).cloned());
        div()
            .flex()
            .gap(px(16.0))
            .px(px(PAD))
            .py(px(8.0))
            .child(div().w(px(120.0)).flex_none().pt(px(5.0)).child(label.to_string()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(control)
                    .when(!hint.is_empty(), |el| {
                        el.child(div().text_size(px(TEXT_XS)).text_color(th.muted).child(hint.to_string()))
                    })
                    .children(error.map(|e| div().text_size(px(TEXT_XS)).text_color(th.bad).child(e))),
            )
            .into_any_element()
    }

    // ── Pages ──

    fn sources(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let th = cx.global::<Theme>().clone();
        let config = cx.global::<AppState>().config.clone();
        let mut sections = vec![button(&th, "refresh", "Refresh previews", th.fg)
            .on_click(cx.listener(|_, _, _, cx| cx.notify())).into_any_element()];
        if config.sources.is_empty() {
            sections.push(heading(&th, "No shared sources", "Define a [[source]] in the config file."));
        }
        for (i, source) in config.sources.iter().enumerate() {
            let f = |key| (Scope::Source(i), key);
            let consumers = consumers(&config, &source.id);
            let latest = crate::source::Sources::latest(&source.id, cx);
            let preview = match latest {
                None => "No reading yet".to_string(),
                Some(crate::sample::Sample::Text(s) | crate::sample::Sample::Error(s)) => s.chars().take(180).collect(),
                Some(crate::sample::Sample::Object(fields)) => fields.iter().take(8)
                    .map(|(k, v)| format!("{k} = {}", v.to_string().chars().take(38).collect::<String>()))
                    .collect::<Vec<_>>().join("  ·  "),
            };
            let mut rows = vec![
                self.text_row("Command", f("command"), Kind::Code, source.command.clone(), "echo 42",
                    "Saving restarts this command for every linked view.", window, cx),
                self.text_row("Interval", f("interval"), Kind::Number, num(source.interval), "2",
                    "Seconds between polls. Streams ignore this value.", window, cx),
                self.row(&th, "Stream", Some(f("stream")), "JSON Lines requires streaming.",
                    self.toggle(f("stream"), source.stream, cx)),
            ];
            for (label, text) in [("Used by", consumers.join(", ")), ("Last reading", preview)] {
                rows.push(self.row(&th, label, None, "", div().text_size(px(TEXT_XS)).child(text).into_any_element()));
            }
            sections.push(card(&th, &source.id, &format!("{} views · {:?}", consumers.len(), source.format), rows));
        }
        sections
    }

    fn general(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let th = cx.global::<Theme>().clone();
        let config = cx.global::<AppState>().config.clone();
        let theme = &config.theme;
        let t = |key| (Scope::Theme, key);

        let appearance = vec![
            self.row(&th, "Mode", Some(t("mode")), "System follows macOS when the config loads.",
                self.choice(t("mode"), &[("Dark", "dark"), ("Light", "light"), ("System", "system")], &theme.mode, cx)),
            {
                let c = self.input(t("accent"), Kind::Color, theme.accent.clone().unwrap_or_default(), "Built-in", vec![th.accent], window, cx);
                self.row(&th, "Accent", Some(t("accent")), "Cursor and selection.", c)
            },
            {
                let c = self.input(t("opacity"), Kind::Number, num(theme.opacity), "0.88", vec![], window, cx);
                self.row(&th, "Opacity", Some(t("opacity")), "Panel background, 0.2 to 1. Below 1 the desktop blurs through.", c)
            },
            {
                let c = self.input(t("radius"), Kind::Number, num(theme.radius), "8", vec![], window, cx);
                self.row(&th, "Corner radius", Some(t("radius")), "", c)
            },
            self.row(&th, "Window frame", Some(t("border")), "Rounded corners, hairline border and shadow around panels.",
                self.toggle(t("border"), theme.border, cx)),
            {
                let c = self.input(t("font"), Kind::Text, theme.font.clone(), ".SystemUIFont", vec![], window, cx);
                self.row(&th, "Font", Some(t("font")), "", c)
            },
            {
                let c = self.input(t("mono"), Kind::Text, theme.mono.clone(), "Menlo", vec![], window, cx);
                self.row(&th, "Mono font", Some(t("mono")), "Text views and commands.", c)
            },
            {
                let c = self.input(t("palette"), Kind::Colors, theme.palette.join(", "), "Built-in series colors", th.palette.clone(), window, cx);
                self.row(&th, "Palette", Some(t("palette")), "Series colors in order, comma-separated.", c)
            },
        ];

        let colors = TOKENS
            .iter()
            .map(|&(label, key)| {
                let field = (Scope::Colors, key);
                let effective = match key {
                    "background" => th.bg,
                    "raised" => th.raised,
                    "foreground" => th.fg,
                    "muted" => th.muted,
                    "border" => th.border,
                    "track" => th.track,
                    "hover" => th.hover,
                    "good" => th.good,
                    "warn" => th.warn,
                    _ => th.bad,
                };
                let current = theme.colors.get(key).cloned().unwrap_or_default();
                let c = self.input(field, Kind::Color, current, "Built-in", vec![effective], window, cx);
                self.row(&th, label, Some(field), "", c)
            })
            .collect();

        let a = |key| (Scope::Agent, key);
        let agent = vec![
            self.row(&th, "Default", Some(a("default")), "Which CLI the assistant starts with.",
                self.choice(a("default"), &[("Claude", "claude"), ("Codex", "codex")], &config.agent.default, cx)),
            {
                let c = self.input(a("claude"), Kind::Words, config.agent.claude.join(" "), "claude -p", vec![], window, cx);
                self.row(&th, "Claude command", Some(a("claude")), "Arguments separated by spaces. The prompt arrives on stdin.", c)
            },
            {
                let c = self.input(a("codex"), Kind::Words, config.agent.codex.join(" "), "codex exec", vec![], window, cx);
                self.row(&th, "Codex command", Some(a("codex")), "", c)
            },
        ];

        vec![
            card(&th, "Appearance", "", appearance),
            card(&th, "Colors", "Blank keeps the built-in color for the mode.", colors),
            card(&th, "Assistant", "", agent),
        ]
    }

    fn panel(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let th = cx.global::<Theme>().clone();
        let Some(panel) = cx.global::<AppState>().config.panels.get(i).cloned() else { return vec![] };
        let p = |key| (Scope::Panel(i), key);

        let mut rows = vec![];
        for (label, key, kind, current, placeholder, hint) in [
            ("Title", "title", Kind::Text, panel.title.clone(), "Panel", ""),
            ("Width", "width", Kind::Number, num(panel.width), "280", ""),
            ("Height", "height", Kind::Number, opt(panel.height), "Fits the content", "Fixed height; the content scrolls."),
            ("Columns", "columns", Kind::Whole, num(panel.columns), "1", "Layout grid. Each widget spans one or more."),
            ("X", "x", Kind::Number, opt(panel.x), "Auto", "Screen position. Blank lines panels up from the top right."),
            ("Y", "y", Kind::Number, opt(panel.y), "Auto", ""),
        ] {
            let c = self.input(p(key), kind, current, placeholder, vec![], window, cx);
            rows.push(self.row(&th, label, Some(p(key)), hint, c));
        }
        rows.insert(
            4,
            self.row(&th, "Floating", Some(p("floating")), "Always on top, on every Space, never takes focus.",
                self.toggle(p("floating"), panel.floating, cx)),
        );

        let name = panel.title.clone();
        let delete_panel = button(&th, "delete-panel", "Delete panel", th.bad)
            .on_click(cx.listener(move |this, _, window, cx| this.confirm_delete(Scope::Panel(i), name.clone(), window, cx)));

        let mut widgets: Vec<AnyElement> = vec![];
        for (j, w) in panel.widgets.iter().enumerate() {
            let open = self.open == Some(j);
            let view = view_name(w.view);
            let summary = w
                .title
                .clone()
                .or(w.label.clone())
                .or(w.source.clone())
                .unwrap_or_else(|| w.command.as_deref().unwrap_or_default().lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string());
            let header = div()
                .id(("widget-header", j))
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(PAD))
                .h(px(36.0))
                .cursor_pointer()
                .hover(|s| s.bg(th.hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.commit_all(cx);
                    this.open = if open { None } else { Some(j) };
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_none()
                        .w(px(48.0))
                        .text_size(px(TEXT_XS))
                        .text_color(th.muted)
                        .child(view.to_string()),
                )
                .child(div().flex_1().min_w_0().truncate().child(summary.clone()))
                .child(div().text_color(th.muted).child(if open { "−" } else { "+" }));

            let mut card_el = div().flex().flex_col().child(header);
            if open {
                card_el = card_el.child(self.widget(i, j, w, summary, window, cx));
            }
            widgets.push(
                card_el
                    .rounded(px(th.radius))
                    .bg(th.raised)
                    .border_1()
                    .border_color(if open { th.accent.opacity(0.5) } else { th.border })
                    .overflow_hidden()
                    .into_any_element(),
            );
        }
        let add_widget = button(&th, "add-widget", "+ Add widget", th.fg).on_click(cx.listener(move |this, _, _, cx| {
            if let Some(j) = this.restructure(|doc| add_widget(doc, i), cx) {
                this.open = Some(j);
            }
        }));

        vec![
            card(&th, "Panel", "", rows),
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(heading(&th, "Widgets", "Click a widget to edit it. Commands save when you leave the field."))
                .children(widgets)
                .child(div().flex().justify_between().child(add_widget).child(delete_panel))
                .into_any_element(),
        ]
    }

    fn widget(
        &mut self,
        i: usize,
        j: usize,
        w: &config::WidgetConfig,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = cx.global::<Theme>().clone();
        let f = |key| (Scope::Widget(i, j), key);
        let view = view_name(w.view);
        let numeric = matches!(w.view, View::Bar | View::Ring | View::Gauge | View::Chart);

        let mut rows = vec![self.row(&th, "View", Some(f("view")), "", self.choice(f("view"), &VIEWS, view, cx))];
        if let Some(id) = &w.source {
            let control = button(&th, ("open-source", j), id, th.fg)
                .on_click(cx.listener(|this, _, _, cx| this.show(Page::Sources, cx))).into_any_element();
            rows.push(self.row(&th, "Source", None, "Open shared commands and schedules.", control));
            if let Some(field) = &w.field {
                rows.push(self.text_row("Field", f("field"), Kind::Text, field.clone(), "Key", "Top-level JSON key.", window, cx));
                if let Some(crate::sample::Sample::Object(fields)) = crate::source::Sources::latest(id, cx) {
                    let keys = div().flex().flex_wrap().gap(px(3.0)).children(
                        fields.keys().filter(|key| !key.trim().is_empty()).take(30).enumerate().map(|(n, key)| {
                            let target = f("field");
                            let value = key.clone();
                            button(&th, ("key", n), key, if field == key { th.accent } else { th.fg })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_now(target, Value::from(value.clone()), cx);
                                }))
                        }));
                    rows.push(self.row(&th, "Sample keys", None, "Select a key from the last reading.", keys.into_any_element()));
                }
            }
        } else {
            rows.push(self.text_row("Command", f("command"), Kind::Code, w.command.clone().unwrap_or_default(), "echo 42", "Runs with /bin/sh -c. Enter adds a line.", window, cx));
            rows.push(self.text_row("Interval", f("interval"), Kind::Number, num(w.interval.unwrap_or(2.0)), "2", "Seconds between runs. 0 runs once.", window, cx));
            rows.push(self.row(&th, "Stream", Some(f("stream")), "The command keeps running; every line is a new reading.",
                self.toggle(f("stream"), w.stream.unwrap_or_default(), cx)));
        }
        rows.push(self.text_row("Title", f("title"), Kind::Text, w.title.clone().unwrap_or_default(), "None", "Section heading above the widget.", window, cx));
        rows.push(self.text_row("Label", f("label"), Kind::Text, w.label.clone().unwrap_or_default(), "None", "Caption.", window, cx));
        rows.push(self.text_row("Span", f("span"), Kind::Whole, num(w.span), "1", "Grid columns to occupy.", window, cx));
        if numeric || w.view == View::Rows {
            rows.push(self.text_row("Unit", f("unit"), Kind::Text, w.unit.clone(), "None", "Appended to values, e.g. % or  MB.", window, cx));
        }
        if numeric {
            let hint = if w.view == View::Chart { "Full scale. Blank scales to the data." } else { "Full scale. Blank is 100." };
            rows.push(self.text_row("Max", f("max"), Kind::Number, opt(w.max), "Auto", hint, window, cx));
        }
        if numeric || w.view == View::Rows {
            let swatches = (0..w.colors.len().max(1)).map(|k| th.series(k, &w.colors)).collect();
            let c = self.input(f("colors"), Kind::Colors, w.colors.join(", "), "Theme palette", swatches, window, cx);
            rows.push(self.row(&th, "Colors", Some(f("colors")), "Series colors for this widget, comma-separated.", c));
        }
        match w.view {
            View::Rows => {
                rows.push(self.text_row("Labels", f("labels"), Kind::List, w.labels.join(", "), "None", "For lines without a label, comma-separated.", window, cx));
                rows.push(self.row(&th, "Legend", Some(f("legend")), "Color swatch per row.", self.toggle(f("legend"), w.legend, cx)));
            }
            View::Table => {
                rows.push(self.text_row("Columns", f("columns"), Kind::List, w.columns.join(", "), "None", "Column headings, comma-separated.", window, cx));
            }
            View::Gauge => {
                let thresholds = w.thresholds.map(|[a, b]| format!("{a}, {b}")).unwrap_or_default();
                rows.push(self.text_row("Thresholds", f("thresholds"), Kind::Pair, thresholds, "60, 85", "Where the warn and bad zones start.", window, cx));
                rows.push(self.text_row("Zone names", f("labels"), Kind::List, w.labels.join(", "), "Normal, Warning, Critical", "", window, cx));
            }
            View::Chart => {
                rows.push(self.text_row("Samples", f("samples"), Kind::Whole, num(w.samples), "60", "Readings kept.", window, cx));
                rows.push(self.text_row("Plot height", f("height"), Kind::Number, num(w.height), "56", "", window, cx));
            }
            _ => {}
        }
        if matches!(w.view, View::Rows | View::Table) {
            rows.push(self.text_row("Delimiter", f("delimiter"), Kind::Text, w.delimiter.clone().unwrap_or_default(), "Tab or “: ”", "What splits a line.", window, cx));
        }

        let delete = button(&th, ("delete-widget", j), "Delete widget", th.bad)
            .on_click(cx.listener(move |this, _, window, cx| this.confirm_delete(Scope::Widget(i, j), name.clone(), window, cx)));
        div()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(th.border)
            .children(rows)
            .child(div().flex().justify_end().px(px(PAD)).py(px(8.0)).child(delete))
            .into_any_element()
    }
}

fn view_name(view: View) -> &'static str {
    match view {
        View::Rows => "rows",
        View::Table => "table",
        View::Bar => "bar",
        View::Ring => "ring",
        View::Gauge => "gauge",
        View::Chart => "chart",
        View::Text => "text",
    }
}

fn heading(th: &Theme, title: &str, hint: &str) -> AnyElement {
    div()
        .flex()
        .items_baseline()
        .gap(px(8.0))
        .px(px(2.0))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
        .when(!hint.is_empty(), |el| el.child(div().text_size(px(TEXT_XS)).text_color(th.muted).child(hint.to_string())))
        .into_any_element()
}

fn card(th: &Theme, title: &str, hint: &str, rows: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(heading(th, title, hint))
        .child(
            div()
                .rounded(px(th.radius))
                .bg(th.raised)
                .border_1()
                .border_color(th.border)
                .flex()
                .flex_col()
                .children(rows.into_iter().enumerate().map(|(k, row)| {
                    div().when(k > 0, |el| el.border_t_1().border_color(th.border)).child(row)
                })),
        )
        .into_any_element()
}

fn button(th: &Theme, id: impl Into<gpui::ElementId>, label: &str, color: Hsla) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(26.0))
        .px(px(10.0))
        .rounded(px(th.radius * 0.75))
        .flex()
        .items_center()
        .text_size(px(TEXT_XS))
        .text_color(color)
        .border_1()
        .border_color(th.border)
        .cursor_pointer()
        .hover(|s| s.bg(th.hover))
        .active(|s| s.opacity(0.7))
        .child(label.to_string())
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = cx.global::<Theme>().clone();
        let state = cx.global::<AppState>();
        let titles: Vec<String> = state.config.panels.iter().map(|p| p.title.clone()).collect();
        let path = state.path.display().to_string();
        let load_error = state.error.clone();
        if let Page::Panel(i) = self.page
            && i >= titles.len()
        {
            self.page = Page::General;
        }

        let nav = |id: SharedString, label: String, page: Page, cx: &mut Context<Self>| {
            let selected = self.page == page;
            div()
                .id(id)
                .h(px(26.0))
                .px(px(8.0))
                .rounded(px(th.radius * 0.75))
                .flex()
                .items_center()
                .cursor_pointer()
                .when(selected, |el| el.bg(th.hover))
                .when(!selected, |el| el.text_color(th.muted).hover(|s| s.text_color(th.fg)))
                .on_click(cx.listener(move |this, _, _, cx| this.show(page, cx)))
                .child(div().truncate().child(label))
        };

        let mut sidebar = div()
            .w(px(180.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .pt(px(46.0)) // clear of the traffic lights
            .px(px(8.0))
            .pb(px(8.0))
            .border_r_1()
            .border_color(th.border)
            .bg(th.raised)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(nav("nav-general".into(), "General".into(), Page::General, cx))
            .child(nav("nav-templates".into(), "Templates".into(), Page::Templates, cx))
            .child(nav("nav-sources".into(), "Sources".into(), Page::Sources, cx))
            .child(
                div()
                    .pt(px(12.0))
                    .pb(px(4.0))
                    .px(px(8.0))
                    .text_size(px(TEXT_XS))
                    .text_color(th.muted)
                    .child("Panels"),
            );
        for (i, title) in titles.iter().enumerate() {
            sidebar = sidebar.child(nav(format!("nav-panel-{i}").into(), title.clone(), Page::Panel(i), cx));
        }
        let sidebar = sidebar
            .child(
                div()
                    .id("add-panel")
                    .h(px(26.0))
                    .px(px(8.0))
                    .rounded(px(th.radius * 0.75))
                    .flex()
                    .items_center()
                    .text_color(th.muted)
                    .cursor_pointer()
                    .hover(|s| s.text_color(th.fg).bg(th.hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(i) = this.restructure(add_panel, cx) {
                            this.show(Page::Panel(i), cx);
                        }
                    }))
                    .child("+ New panel"),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("open-file")
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(th.radius * 0.75))
                    .text_size(px(TEXT_XS))
                    .text_color(th.muted)
                    .cursor_pointer()
                    .hover(|s| s.text_color(th.fg).bg(th.hover))
                    .on_click(|_, _, cx| crate::open_config_file(cx))
                    .child("Open config file")
                    .child(div().truncate().child(path)),
            );

        let (title, sections) = match self.page {
            Page::General => ("General".to_string(), self.general(window, cx)),
            Page::Templates => ("Templates".to_string(), self.gallery(window, cx)),
            Page::Sources => ("Sources".to_string(), self.sources(window, cx)),
            Page::Panel(i) => (titles[i].clone(), self.panel(i, window, cx)),
        };
        let banner = |text: SharedString| {
            div()
                .px(px(PAD))
                .py(px(8.0))
                .rounded(px(th.radius))
                .bg(th.bad.opacity(0.12))
                .text_color(th.bad)
                .text_size(px(TEXT_XS))
                .child(text)
        };

        let content = div()
            .id("page")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .px(px(24.0))
                    .pt(px(14.0))
                    .pb(px(24.0))
                    .child(
                        div()
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .text_size(px(17.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                            .child(title),
                    )
                    .children(load_error.map(|e| banner(format!("The config file doesn't load, so the dashboard shows the last good version: {e}").into())))
                    .children(self.notice.clone().map(banner))
                    .children(sections),
            );

        div()
            .size_full()
            .flex()
            .bg(th.bg)
            .text_color(th.fg)
            .font_family(th.font.clone())
            .text_size(px(13.0))
            .line_height(px(18.0))
            .child(sidebar)
            .child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"# My dashboard
[theme]
mode = "dark"        # dark | light | system

[[panel]]
title = "RAM"

[[panel.widget]]
view = "ring"
command = '''
vm_stat | awk '{print $1}'
'''

# ── Second ──
[[panel]]
title = "CPU"

[[panel.widget]]
command = "echo 1"
"#;

    fn edit<T>(text: &str, f: impl FnOnce(&mut DocumentMut) -> Result<T, String>) -> String {
        apply(text, f).unwrap().0
    }

    #[test]
    fn source_edits_reach_all_consumers_without_changing_other_sections() {
        let text = config::DEFAULT_CONFIG;
        let out = edit(text, |d| set(d, Scope::Source(0), "interval", Some(7.into())));
        let cfg = config::parse(&out).unwrap();
        assert_eq!(consumers(&cfg, "memory").len(), 7);
        assert_eq!(cfg.panels[0].widgets[0].input.interval, 7.0);
        assert_eq!(cfg.panels[1], config::parse(text).unwrap().panels[1]);
        assert!(out.contains("# ── RAM"));
        assert!(apply(text, |d| set(d, Scope::Source(0), "command", None)).is_err());
    }

    #[test]
    fn set_keeps_comments_and_trailing_notes() {
        let out = edit(SAMPLE, |doc| set(doc, Scope::Theme, "mode", Some("light".into())));
        assert!(out.contains("mode = \"light\"        # dark | light | system"), "{out}");
        assert!(out.starts_with("# My dashboard"));
        assert!(out.contains("# ── Second ──"));
    }

    #[test]
    fn set_reaches_widgets_and_new_tables() {
        let out = edit(SAMPLE, |doc| set(doc, Scope::Widget(1, 0), "interval", Some(5.into())));
        assert_eq!(config::parse(&out).unwrap().panels[1].widgets[0].interval, Some(5.0));
        let out = edit(SAMPLE, |doc| set(doc, Scope::Colors, "bad", Some("#ff0000".into())));
        assert_eq!(config::parse(&out).unwrap().theme.colors["bad"], "#ff0000");
        let out = edit(SAMPLE, |doc| set(doc, Scope::Agent, "default", Some("codex".into())));
        assert_eq!(config::parse(&out).unwrap().agent.default, "codex");
    }

    #[test]
    fn multiline_commands_round_trip() {
        let command = "ps -A | awk '{s+=$1} END {printf \"%d\\n\", s}'\nsleep 1\n";
        let out = edit(SAMPLE, |doc| set(doc, Scope::Widget(0, 0), "command", to_value(Kind::Code, command)?));
        assert_eq!(config::parse(&out).unwrap().panels[0].widgets[0].command.as_deref(), Some(command));
    }

    #[test]
    fn blank_removes_the_key() {
        let out = edit(SAMPLE, |doc| set(doc, Scope::Panel(0), "title", to_value(Kind::Text, "  ")?));
        assert_eq!(config::parse(&out).unwrap().panels[0].title, "Panel");
    }

    #[test]
    fn add_and_remove_keep_order() {
        let out = edit(SAMPLE, |doc| add_widget(doc, 0));
        let config = config::parse(&out).unwrap();
        assert_eq!(config.panels[0].widgets.len(), 2);
        assert_eq!(config.panels[1].title, "CPU");
        assert!(out.find("command = \"date\"").unwrap() < out.find("# ── Second ──").unwrap(), "{out}");

        let out = edit(SAMPLE, add_panel);
        let config = config::parse(&out).unwrap();
        assert_eq!(config.panels[2].title, "Panel 3");
        assert_eq!(config.panels[2].widgets.len(), 1);

        let out = edit(SAMPLE, |doc| remove(doc, Scope::Panel(0)));
        assert_eq!(config::parse(&out).unwrap().panels[0].title, "CPU");
        let out = edit(SAMPLE, |doc| remove(doc, Scope::Widget(1, 0)));
        assert!(config::parse(&out).unwrap().panels[1].widgets.is_empty());
    }

    #[test]
    fn values_are_checked_before_writing() {
        assert!(to_value(Kind::Number, "wide").is_err());
        assert!(to_value(Kind::Whole, "0").is_err());
        assert!(to_value(Kind::Color, "blue").is_err());
        assert!(to_value(Kind::Pair, "60").is_err());
        assert_eq!(to_value(Kind::Number, "280").unwrap().unwrap().as_integer(), Some(280));
        assert_eq!(to_value(Kind::Number, "0.5").unwrap().unwrap().as_float(), Some(0.5));
        let words = to_value(Kind::Words, "claude -p  --x").unwrap().unwrap();
        assert_eq!(words.as_array().unwrap().len(), 3);
        // A value of the wrong type for its key is refused instead of breaking the file.
        assert!(apply(SAMPLE, |doc| set(doc, Scope::Panel(0), "width", Some("wide".into()))).is_err());
    }
}
