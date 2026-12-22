//! Compiled-in dashboard recipes. Listing and rendering never start a command.
use crate::{config, live, panel::Panel, source::Sources, theme::Theme};
use gpui::{App, WindowBackgroundAppearance, prelude::*};

pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub parameter: Option<&'static str>,
    text: &'static str,
}

macro_rules! recipe {
    ($id:literal, $name:literal, $desc:literal, $param:expr) => {
        Template {
            id: $id,
            name: $name,
            description: $desc,
            parameter: $param,
            text: include_str!(concat!("../templates/", $id, ".toml")),
        }
    };
}

pub const CATALOG: &[Template] = &[
    recipe!(
        "ports",
        "Listening ports",
        "See which of your processes owns each TCP port. Uses lsof.",
        None
    ),
    recipe!(
        "http",
        "Local HTTP",
        "Check the response code and latency of GET / on 127.0.0.1. Uses curl.",
        Some("Port, e.g. 3000")
    ),
    recipe!(
        "docker",
        "Docker containers",
        "Compare CPU and memory for running containers in your Docker context.",
        None
    ),
    recipe!(
        "ollama",
        "Loaded models",
        "See model size and CPU or GPU placement in Ollama.",
        None
    ),
    recipe!(
        "git",
        "Working tree",
        "See branch and file changes in a trusted Git checkout.",
        Some("Absolute checkout path")
    ),
    recipe!(
        "reviews",
        "Review requests",
        "See open PRs requesting your review. Requires gh auth login.",
        None
    ),
    recipe!(
        "actions",
        "GitHub Actions",
        "Follow recent workflow runs for a repository. Requires gh auth login.",
        Some("OWNER/REPO")
    ),
    recipe!(
        "disk",
        "Home volume",
        "Watch disk capacity and available space on your home volume.",
        None
    ),
    recipe!(
        "battery",
        "Battery",
        "See power source, charge and time estimate from macOS.",
        None
    ),
];

impl Template {
    pub fn render(&self, arg: Option<&str>) -> Result<String, String> {
        let text = match (self.id, arg) {
            ("http", Some(s)) => {
                let port = s
                    .parse::<u16>()
                    .ok()
                    .filter(|p| *p != 0)
                    .ok_or("Use a port from 1 to 65535.")?;
                self.text.replace("PORT", &port.to_string())
            }
            ("actions", Some(repo)) => {
                let valid = |s: &str| {
                    !s.is_empty()
                        && !s.starts_with('-')
                        && !matches!(s, "." | "..")
                        && s.bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
                };
                if repo.len() > 140
                    || !repo
                        .split_once('/')
                        .is_some_and(|(a, b)| valid(a) && valid(b))
                {
                    return Err("Enter a GitHub repository as OWNER/REPO.".into());
                }
                self.text.replace("REPOSITORY", repo)
            }
            ("git", Some(path)) => {
                if !std::path::Path::new(path).is_absolute() || path.contains(char::is_control) {
                    return Err("Use an absolute path to a trusted checkout.".into());
                }
                // Shell-quote the path, then let the TOML serializer encode the entire command.
                let mut doc = self
                    .text
                    .parse::<toml_edit::DocumentMut>()
                    .map_err(|e| e.to_string())?;
                let cmd = &mut doc["panel"][0]["widget"][0]["command"];
                let quoted = format!("'{}'", path.replace('\'', "'\\''"));
                *cmd = toml_edit::value(
                    cmd.as_str()
                        .ok_or("Missing Git command")?
                        .replace("CHECKOUT", &quoted),
                );
                doc.to_string()
            }
            (_, None) if self.parameter.is_none() => self.text.to_owned(),
            (_, None) => return Err(format!("{} needs {}", self.id, self.parameter.unwrap())),
            _ => return Err(format!("{} takes no arguments", self.id)),
        };
        config::parse(&text)?;
        Ok(text)
    }
}

pub fn dispatch(args: &[String]) -> Result<(), String> {
    let usage = "Use telltale templates or telltale template show|run NAME [VALUE]";
    if args.len() == 1
        || matches!(&args[1..], [flag] if matches!(flag.as_str(),"list"|"--help"|"-h"))
    {
        println!("{usage}\n");
        for t in CATALOG {
            let arg = t.parameter.map(|p| format!(" <{p}>")).unwrap_or_default();
            println!(
                "{:32} {} — {}",
                format!("{}{arg}", t.id),
                t.name,
                t.description
            );
        }
        return Ok(());
    }
    let [_, verb, id, rest @ ..] = args else {
        return Err(usage.into());
    };
    if rest.len() > 1 || !matches!(verb.as_str(), "show" | "run") {
        return Err(usage.into());
    }
    let template = CATALOG
        .iter()
        .find(|t| t.id == id)
        .ok_or_else(|| format!("Unknown template {id:?}. See telltale templates."))?;
    let text = template.render(rest.first().map(String::as_str))?;
    if verb == "show" {
        print!("{text}");
        return Ok(());
    }
    let cfg = config::parse(&text)?
        .panels
        .into_iter()
        .next()
        .ok_or("Empty template")?;
    open(cfg);
    Ok(())
}

// The temporary window has no saved panel index, config file, or settings actions.
fn open(cfg: config::PanelConfig) {
    gpui_platform::application().run(move |cx: &mut App| {
        cx.set_global(Theme::new(&Default::default(), true));
        cx.set_global(Sources::default());
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let mut spec = live::Spec::new(config::View::Text);
        spec.width = cfg.width;
        let mut options = live::options(&spec, 0, cx);
        options.window_background = WindowBackgroundAppearance::Blurred;
        let opening = cx.open_window(options, move |_, cx| cx.new(|cx| Panel::temporary(cfg, cx)));
        cx.spawn(async move |cx| {
            if let Err(e) = opening.await {
                eprintln!("telltale: {e}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_templates_are_self_contained_panels() {
        let mut ids = std::collections::HashSet::new();
        let mut combined = config::DEFAULT_CONFIG.to_string();
        for t in CATALOG {
            assert!(ids.insert(t.id));
            let arg = match t.id {
                "git" => Some("/tmp/Jeff's repos"),
                "http" => Some("8080"),
                "actions" => Some("owner/project"),
                _ => None,
            };
            let s = t.render(arg).unwrap();
            let cfg = config::parse(&s).unwrap();
            assert_eq!(cfg.panels.len(), 1);
            assert!(!cfg.panels[0].widgets.is_empty());
            for w in &cfg.panels[0].widgets {
                assert!(w.input.interval >= 5.0);
            }
            combined.push('\n');
            combined.push_str(&s);
        }
        config::parse(&combined).unwrap();
    }

    #[test]
    fn parameter_boundaries() {
        for t in CATALOG {
            assert!(t.render(Some("x;echo unexpected")).is_err());
            assert_eq!(t.render(None).is_err(), t.parameter.is_some());
        }
        for s in ["0", "65536", "-1", "3000/anything"] {
            assert!(
                CATALOG
                    .iter()
                    .find(|t| t.id == "http")
                    .unwrap()
                    .render(Some(s))
                    .is_err()
            )
        }
        for s in [
            "--help/repo",
            "one/two/three",
            "owner/",
            "owner/a;true",
            "user/..",
        ] {
            assert!(
                CATALOG
                    .iter()
                    .find(|t| t.id == "actions")
                    .unwrap()
                    .render(Some(s))
                    .is_err()
            )
        }
    }
}
