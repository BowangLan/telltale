mod chat;
mod cli;
mod live;
mod job;
mod project;
mod layout;
mod publish;
mod config;
mod panel;
mod runner;
mod sample;
mod settings;
mod source;
mod text_input;
mod templates;
mod theme;
mod widget;
mod workspace;

use std::{path::PathBuf, time::{Duration, SystemTime}};

use gpui::{
    App, Bounds, Focusable, Global, KeyBinding, Menu, MenuItem, SharedString, TitlebarOptions,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, actions, point, prelude::*, px, size,
};
use gpui_platform::application;

use chat::Chat;
use config::{Config, PanelConfig};
use panel::Panel;
use settings::{Page, Settings};
use theme::Theme;

actions!(telltale, [Quit, OpenSettings, OpenConfig, Reload, Ask, CloseWindow, SaveLayout, ArrangePanels, HideDashboard]);

pub struct AppState {
    pub path: PathBuf,
    pub config: Config,
    /// Why the config file on disk could not be applied, if it could not.
    pub error: Option<SharedString>,
    modified: Option<SystemTime>,
    /// Per configured panel: its window, and whether it was opened floating.
    panels: Vec<Option<(WindowHandle<Panel>, bool)>>,
    chat: Option<WindowHandle<Chat>>,
    settings: Option<WindowHandle<Settings>>,
}

impl Global for AppState {}

/// Icons are compiled in, so the binary needs no files beside it.
struct Assets;

impl gpui::AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        Ok(match path {
            "icons/edit.svg" => Some(include_bytes!("../assets/icons/edit.svg").as_slice().into()),
            "icons/ask.svg" => Some(include_bytes!("../assets/icons/ask.svg").as_slice().into()),
            _ => None,
        })
    }

    fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

fn config_path() -> PathBuf {
    std::env::var_os("TELLTALE_CONFIG").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/telltale/config.toml")
    })
}

fn modified(path: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// Reads the config file and applies it. A file that fails to parse changes
/// nothing except `AppState::error`.
pub fn reload(cx: &mut App) {
    let path = cx.global::<AppState>().path.clone();
    let parsed = std::fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| config::parse(&text));
    let stamp = modified(&path);
    let state = cx.global_mut::<AppState>();
    state.modified = stamp;
    match parsed {
        Err(error) => state.error = Some(error.into()),
        Ok(config) => {
            state.error = None;
            state.config = config.clone();
            let dark = matches!(
                cx.window_appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            );
            cx.set_global(Theme::new(&config.theme, dark));
            sync_panels(config.panels, cx);
        }
    }
    cx.refresh_windows();
}

fn sync_panels(configs: Vec<PanelConfig>, cx: &mut App) {
    let theme = &cx.global::<AppState>().config.theme;
    let (border, radius) = (theme.border, theme.radius);
    let mut slots = std::mem::take(&mut cx.global_mut::<AppState>().panels);
    slots.resize(slots.len().max(configs.len()), None);
    for (i, slot) in slots.iter_mut().enumerate() {
        let cfg = configs.get(i).cloned();
        let reused = match (&slot, &cfg) {
            (Some((window, floating)), Some(cfg)) if *floating == cfg.floating => window
                .update(cx, |panel, window, cx| {
                    set_window_border(window, border, radius);
                    panel.set_config(cfg.clone(), cx)
                })
                .is_ok(),
            _ => false,
        };
        if reused {
            continue;
        }
        let old = slot.take().map(|(window, _)| window);
        match cfg {
            Some(cfg) => open_panel(i, cfg, old, cx),
            None => close(old, cx),
        }
    }
    slots.truncate(configs.len());
    cx.global_mut::<AppState>().panels = slots;
}

fn close(window: Option<WindowHandle<Panel>>, cx: &mut App) {
    if let Some(window) = window {
        window.update(cx, |_, window, _| window.remove_window()).ok();
    }
}

fn open_panel(index: usize, cfg: PanelConfig, replaces: Option<WindowHandle<Panel>>, cx: &mut App) {
    let screen = cx.primary_display().map(|display| display.bounds()).unwrap_or_default();
    let width = px(cfg.width);
    let screens = workspace::screens(cx);
    let origin = workspace::origin(&cfg, index, screen, &screens);
    // Keep the live widget entities (including history) across a window replacement.
    let existing = replaces.and_then(|handle| handle.entity(cx).ok());
    let floating = cfg.floating;
    let translucent = cx.global::<Theme>().opacity < 1.0;
    let theme = &cx.global::<AppState>().config.theme;
    let (border, radius) = (theme.border, theme.radius);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            origin,
            size(width, px(cfg.height.unwrap_or(320.0))),
        ))),
        titlebar: None,
        kind: if floating { WindowKind::PopUp } else { WindowKind::Normal },
        focus: !floating,
        is_resizable: false,
        window_background: if translucent {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        },
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        set_window_border(window, border, radius);
        if let Some(panel) = existing {
            panel.update(cx, |panel, cx| panel.set_config(cfg, cx));
            panel
        } else {
            cx.new(|cx| Panel::new(index, cfg, cx))
        }
    });
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| {
            // Close the window being replaced only now, so the app never has zero windows.
            if opened.is_ok() { close(replaces, cx); }
            match opened {
                Ok(window) => {
                    if let Some(slot) = cx.global_mut::<AppState>().panels.get_mut(index) {
                        *slot = Some((window, floating));
                    }
                }
                Err(error) => eprintln!("telltale: could not open panel: {error:#}"),
            }
        });
    })
    .detach();
}

/// GPUI always makes macOS windows titled, and AppKit draws rounded corners, a
/// hairline border and a shadow around titled windows. Dropping the titled bit
/// drops all of that, so the content view is clipped to rounded corners instead.
#[cfg(target_os = "macos")]
fn set_window_border(window: &gpui::Window, on: bool, radius: f32) {
    use objc2::{class, msg_send, runtime::{AnyObject, Bool}};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    const TITLED: usize = 1;
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
    unsafe {
        let view = handle.ns_view.as_ptr().cast::<AnyObject>();
        let ns_window: *mut AnyObject = msg_send![view, window];
        if ns_window.is_null() {
            return;
        }
        let mask: usize = msg_send![ns_window, styleMask];
        let want = if on { mask | TITLED } else { mask & !TITLED };
        // Changing the mask costs the window key status, so only when it differs.
        if want != mask {
            let _: () = msg_send![ns_window, setStyleMask: want];
            let _: () = msg_send![ns_window, setHasShadow: Bool::new(on)];
        }
        // Outer corner at 1.5x the theme radius so it nests around the widgets' 0.75x.
        let corner = if on { 0.0 } else { radius as f64 * 1.5 };
        let content: *mut AnyObject = msg_send![ns_window, contentView];
        let _: () = msg_send![content, setWantsLayer: Bool::YES];
        let layer: *mut AnyObject = msg_send![content, layer];
        let _: () = msg_send![layer, setCornerRadius: corner];
        let _: () = msg_send![layer, setMasksToBounds: Bool::new(!on)];
        let curve: *mut AnyObject =
            msg_send![class!(NSString), stringWithUTF8String: c"continuous".as_ptr()];
        let _: () = msg_send![layer, setCornerCurve: curve];
        if !on {
            // An opaque window would paint its background into the clipped corners.
            let clear: *mut AnyObject = msg_send![class!(NSColor), clearColor];
            let _: () = msg_send![ns_window, setOpaque: Bool::NO];
            let _: () = msg_send![ns_window, setBackgroundColor: clear];
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn set_window_border(_: &gpui::Window, _: bool, _: f32) {}

pub fn open_config_file(cx: &mut App) {
    let path = cx.global::<AppState>().path.clone();
    cx.open_with_system(&path);
}

pub fn open_settings(page: Page, cx: &mut App) {
    if let Some(window) = cx.global::<AppState>().settings
        && window
            .update(cx, |settings, window, cx| {
                settings.show(page, cx);
                window.activate_window();
            })
            .is_ok()
    {
        cx.activate(true);
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(760.0), px(600.0)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Settings".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(12.0), px(12.0))),
        }),
        window_min_size: Some(size(px(600.0), px(360.0))),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |_, cx| cx.new(|cx| Settings::new(page, cx)));
    cx.spawn(async move |cx| {
        if let Ok(window) = opening.await {
            cx.update(|cx| {
                cx.global_mut::<AppState>().settings = Some(window);
                cx.activate(true);
            });
        }
    })
    .detach();
}

pub fn open_chat(cx: &mut App) {
    if let Some(window) = cx.global::<AppState>().chat
        && window.update(cx, |_, window, _| window.activate_window()).is_ok()
    {
        cx.activate(true);
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(420.0), px(540.0)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Assistant".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(12.0), px(12.0))),
        }),
        window_min_size: Some(size(px(320.0), px(280.0))),
        ..Default::default()
    };
    let opening = cx.open_window(options, |window, cx| {
        let chat = cx.new(Chat::new);
        window.focus(&chat.focus_handle(cx), cx);
        chat
    });
    cx.spawn(async move |cx| {
        if let Ok(window) = opening.await {
            cx.update(|cx| {
                cx.global_mut::<AppState>().chat = Some(window);
                cx.activate(true);
            });
        }
    })
    .detach();
}

fn main() {
    let argv = std::env::args().skip(1).collect::<Vec<_>>();
    if !argv.is_empty() && !argv[0].starts_with("-psn_") {
        if let Err(error) = cli::dispatch(&argv) {
            eprintln!("telltale: {error}");
            std::process::exit(2);
        }
        return;
    }
    let path = config_path();
    if !path.exists() {
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&path, config::DEFAULT_CONFIG));
        if let Err(error) = written {
            eprintln!("telltale: could not create {}: {error}", path.display());
            std::process::exit(1);
        }
    }

    application().with_assets(Assets).run(move |cx: &mut App| {
        cx.set_global(Theme::new(&Default::default(), true));
        cx.set_global(source::Sources::default());
        cx.set_global(AppState {
            path,
            config: Config::default(),
            error: None,
            modified: None,
            panels: vec![],
            chat: None,
            settings: None,
        });

        text_input::TextInput::bind_keys(cx);
        cx.bind_keys([
            KeyBinding::new("cmd-alt-s", SaveLayout, None),
            KeyBinding::new("cmd-alt-r", ArrangePanels, None),
            KeyBinding::new("cmd-h", HideDashboard, None),
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-,", OpenSettings, None),
            KeyBinding::new("cmd-r", Reload, None),
            KeyBinding::new("cmd-k", Ask, None),
            KeyBinding::new("cmd-w", CloseWindow, None),
        ]);
        cx.on_action(|_: &SaveLayout, cx| cx.defer(workspace::save));
        cx.on_action(|_: &ArrangePanels, cx| cx.defer(|cx| workspace::arrange(cx, false)));
        cx.on_action(|_: &HideDashboard, cx| cx.hide());
        cx.observe_displays(|_, cx| cx.defer(|cx| workspace::arrange(cx, true))).detach();
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &Reload, cx| reload(cx));
        cx.on_action(|_: &Ask, cx| open_chat(cx));
        cx.on_action(|_: &OpenSettings, cx| open_settings(Page::General, cx));
        cx.on_action(|_: &OpenConfig, cx| open_config_file(cx));
        cx.on_action(|_: &CloseWindow, cx| {
            if let Some(window) = cx.active_window() {
                window.update(cx, |_, window, _| window.remove_window()).ok();
            }
        });
        cx.set_menus([Menu {
            name: "Telltale".into(),
            items: vec![
                MenuItem::action("Ask Assistant…", Ask),
                MenuItem::separator(),
                MenuItem::action("Settings…", OpenSettings),
                MenuItem::action("Open Config File", OpenConfig),
                MenuItem::action("Reload Config", Reload),
                MenuItem::separator(),
                MenuItem::action("Save Panel Positions", SaveLayout),
                MenuItem::action("Arrange Panels", ArrangePanels),
                MenuItem::action("Hide Telltale", HideDashboard),
                MenuItem::action("Close Window", CloseWindow),
                MenuItem::action("Quit Telltale", Quit),
            ],
            disabled: false,
        }]);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        reload(cx);

        // Hot reload: poll the file's modification time. Cheap, and no watcher dependency.
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(700)).await;
                cx.update(|cx| {
                    let state = cx.global::<AppState>();
                    if modified(&state.path) != state.modified {
                        reload(cx);
                    }
                });
            }
        })
        .detach();

        #[cfg(feature = "snapshot")]
        if let Some(dir) = std::env::var_os("TELLTALE_SNAPSHOT").map(PathBuf::from) {
            if std::env::var_os("TELLTALE_SNAPSHOT_CHAT").is_some() {
                open_chat(cx);
            }
            // "general", "templates", or a panel index.
            if let Ok(page) = std::env::var("TELLTALE_SNAPSHOT_SETTINGS") {
                let page = match page.as_str() {
                    "templates" => Page::Templates,
                    _ => page.parse().map_or(Page::General, Page::Panel),
                };
                open_settings(page, cx);
            }
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(7)).await;
                cx.update(|cx| {
                    for (i, window) in cx.windows().into_iter().enumerate() {
                        let saved = window.update(cx, |_, window, _| {
                            window.render_to_image()?.save(dir.join(format!("window-{i}.png")))?;
                            anyhow::Ok(())
                        });
                        eprintln!("snapshot {i}: {saved:?}");
                    }
                    cx.quit();
                });
            })
            .detach();
        }

        cx.activate(true);
    });
}
