//! Keep template arguments separate from autosaving dashboard inputs.
use super::*;
use crate::templates::{CATALOG, Template};

fn append(current: &str, recipe: &str) -> Result<(String, usize), String> {
    let dashboard = config::parse(current)?;
    let template = config::parse(recipe)?;
    let [panel] = template.panels.as_slice() else {
        return Err("Expected one template panel".into());
    };
    if dashboard.panels.contains(panel) {
        return Err("This panel is already on your dashboard.".into());
    }

    // A deleted panel can leave a named source behind. Only reuse an exact
    // match. Never attach a different local command to the reviewed panel.
    let mut fragment: DocumentMut = recipe
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    if let Some(sources) = fragment
        .get_mut("source")
        .and_then(Item::as_array_of_tables_mut)
    {
        for (i, source) in template.sources.iter().enumerate().rev() {
            if let Some(found) = dashboard.sources.iter().find(|s| s.id == source.id) {
                if found != source {
                    return Err(format!(
                        "Source {:?} already has different settings. Rename it before adding this panel.",
                        source.id
                    ));
                }
                sources.remove(i);
            }
        }
    }
    let text = format!("{current}\n\n{fragment}");
    let updated = config::parse(&text)?;
    let index = dashboard.panels.len();
    if updated.panels.get(index) != Some(panel) || updated.panels[..index] != dashboard.panels {
        return Err("Could not preserve the dashboard and the reviewed panel.".into());
    }
    Ok((text, index))
}

impl Settings {
    pub(super) fn gallery(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let th = cx.global::<Theme>().clone();
        let mut sections = vec![div().text_color(th.muted)
            .child("Review the command and refresh interval before adding a panel. Saved panels run every time the dashboard opens.")
            .into_any_element()];
        for (category, ids) in [
            (
                "Local development",
                &["ports", "http", "docker", "ollama"][..],
            ),
            ("Code and reviews", &["git", "reviews", "actions"][..]),
            ("Mac", &["disk", "battery"][..]),
        ] {
            let mut rows = Vec::new();
            for template in CATALOG.iter().filter(|t| ids.contains(&t.id)) {
                let input = template.parameter.map(|hint| {
                    let field = self
                        .template_inputs
                        .entry(template.id)
                        .or_insert_with(|| cx.new(|cx| TextInput::new(hint, cx)))
                        .clone();
                    let focus = field.focus_handle(cx).is_focused(window);
                    div()
                        .min_h(px(28.))
                        .px(px(8.))
                        .py(px(5.))
                        .bg(th.bg)
                        .border_1()
                        .border_color(if focus { th.accent } else { th.border })
                        .rounded(px(th.radius * 0.75))
                        .overflow_hidden()
                        .child(field)
                });
                rows.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .px(px(PAD))
                        .py(px(12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(5.))
                                .child(div().font_weight(FontWeight::MEDIUM).child(template.name))
                                .child(
                                    div()
                                        .text_size(px(TEXT_XS))
                                        .text_color(th.muted)
                                        .child(template.description),
                                )
                                .children(input),
                        )
                        .child(
                            button(
                                &th,
                                SharedString::from(format!("review-{}", template.id)),
                                "Review…",
                                th.accent,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.review_template(template, window, cx)
                                },
                            )),
                        )
                        .into_any_element(),
                );
            }
            sections.push(card(&th, category, "", rows));
        }
        sections
    }

    fn review_template(
        &mut self,
        template: &'static Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let arg = self
            .template_inputs
            .get(template.id)
            .map(|input| input.read(cx).text());
        let preview = template.render(arg).and_then(|text| {
            let cfg = config::parse(&text)?;
            let mut commands = vec![];
            for w in &cfg.panels[0].widgets {
                let command = format!("Every {}s\n{}", w.input.interval, w.input.command.trim());
                if !commands.contains(&command) {
                    commands.push(command)
                }
            }
            Ok((text, commands.join("\n\n")))
        });
        let (recipe, commands) = match preview {
            Ok(pair) => pair,
            Err(error) => {
                self.notice = Some(error.into());
                self.scroll.set_offset(Default::default());
                cx.notify();
                return;
            }
        };
        self.notice = None;
        cx.notify();
        let answer = window.prompt(
            PromptLevel::Info,
            &format!("Add “{}” and start polling?", template.name),
            Some(&commands),
            &["Add and run", "Cancel"],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            this.update(cx, |this, cx| {
                match write_text(cx, |current| append(current, &recipe)) {
                    Ok(index) => this.show(Page::Panel(index), cx),
                    Err(error) => {
                        this.notice = Some(error.into());
                        this.scroll.set_offset(Default::default());
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn recipe(id: &str, arg: Option<&str>) -> String {
        CATALOG
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .render(arg)
            .unwrap()
    }

    #[test]
    fn append_preserves_comments_and_other_panels() {
        let mut current = format!("# my theme\n{}", config::DEFAULT_CONFIG);
        for t in CATALOG {
            let arg = match t.id {
                "git" => Some("/tmp/Jeff's repo"),
                "actions" => Some("cli/cli"),
                "http" => Some("5173"),
                _ => None,
            };
            let text = t.render(arg).unwrap();
            let (next, i) = append(&current, &text).unwrap();
            assert!(next.starts_with(&current));
            assert_eq!(i, config::parse(&current).unwrap().panels.len());
            assert!(append(&next, &text).is_err());
            current = next;
        }
    }
    #[test]
    fn source_conflicts_never_substitute_another_command() {
        let disk = recipe("disk", None);
        let (source, _) = disk.split_once("[[panel]]").unwrap();
        let (new, _) = append(source, &disk).unwrap();
        assert_eq!(config::parse(&new).unwrap().sources.len(), 1);
        assert!(append(&source.replace("df -Pk", "echo unexpected"), &disk).is_err());
        assert!(append("a = [", &disk).is_err());
    }

    #[cfg(feature = "snapshot")]
    #[gpui::test]
    fn cancel_review_leaves_dashboard_untouched(cx: &mut gpui::TestAppContext) {
        let path =
            std::env::temp_dir().join(format!("template-review-{}.toml", std::process::id()));
        let content = "# original dashboard";
        std::fs::write(&path, content).unwrap();
        cx.update(|cx| {
            cx.set_global(Theme::new(&Default::default(), true));
            cx.set_global(AppState {
                path: path.clone(),
                config: config::Config::default(),
                error: None,
                modified: None,
                panels: vec![],
                chat: None,
                settings: None,
            });
        });
        let window = cx.add_window(|_, cx| Settings::new(Page::Templates, cx));
        let template = CATALOG.iter().find(|t| t.id == "disk").unwrap();
        window
            .update(cx, |this, window, cx| {
                this.review_template(template, window, cx)
            })
            .unwrap();
        cx.run_until_parked();
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
        std::fs::remove_file(path).unwrap();
    }
}
