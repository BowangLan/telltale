//! Save window origins explicitly. Never move a visible panel on a routine reload.
use crate::{AppState, config::PanelConfig, open_panel, settings};
use gpui::{App, Bounds, Pixels, PlatformDisplay, Point, Window, point, px};

/// A display's bounds in the coordinates `open_window` takes: top left of the primary display.
fn bounds(display: &dyn PlatformDisplay) -> Bounds<Pixels> {
    // GPUI 0.3 on macOS puts every display at origin 0, so ask CoreGraphics.
    #[cfg(target_os = "macos")]
    {
        #[repr(C)]
        struct Rect(f64, f64, f64, f64);
        #[link(name = "CoreGraphics", kind = "framework")]
        unsafe extern "C" {
            fn CGDisplayBounds(display: u32) -> Rect;
        }
        let Rect(x, y, w, h) = unsafe { CGDisplayBounds(u64::from(display.id()) as u32) };
        Bounds::new(point(px(x as f32), px(y as f32)), gpui::size(px(w as f32), px(h as f32)))
    }
    #[cfg(not(target_os = "macos"))]
    display.bounds()
}

pub fn screens(cx: &App) -> Vec<Bounds<Pixels>> {
    cx.displays().iter().map(|display| bounds(&**display)).collect()
}

/// GPUI reports a window origin relative to its display's reported origin.
fn window_origin(window: &Window, cx: &App) -> Point<Pixels> {
    let origin = window.bounds().origin;
    window.display(cx).map_or(origin, |d| origin + bounds(&*d).origin - d.bounds().origin)
}

fn reachable(origin: Point<Pixels>, screens: &[Bounds<Pixels>]) -> bool {
    screens
        .iter()
        .any(|screen| screen.contains(&point(origin.x + px(48.), origin.y + px(18.))))
}

pub fn origin(
    cfg: &PanelConfig,
    index: usize,
    screen: Bounds<Pixels>,
    screens: &[Bounds<Pixels>],
) -> Point<Pixels> {
    let dx = px(cfg.width.max(1.) + 16.);
    let columns = (f32::from(screen.size.width) / f32::from(dx))
        .floor()
        .max(1.) as usize;
    let x = (screen.right() - dx * ((index % columns + 1) as f32)).max(screen.left());
    let rows = ((f32::from(screen.size.height) - 100.) / 40.)
        .floor()
        .max(1.) as usize;
    let y = screen.top() + px(56. + 40. * ((index / columns) % rows) as f32);
    let saved = point(cfg.x.map_or(x, px), cfg.y.map_or(y, px));
    if reachable(saved, screens) {
        saved
    } else {
        point(x, y)
    }
}

pub fn save(cx: &mut App) {
    let slots = cx.global::<AppState>().panels.clone();
    let mut positions = vec![];
    for (i, slot) in slots.into_iter().enumerate() {
        if let Some((window, _)) = slot
            && let Ok(p) = window.update(cx, |_, win, cx| window_origin(win, cx))
        {
            positions.push((i, f32::from(p.x), f32::from(p.y)));
        }
    }
    if let Err(error) = settings::save_positions(cx, &positions) {
        cx.global_mut::<AppState>().error = Some(error.into());
        cx.refresh_windows();
    }
}

pub fn arrange(cx: &mut App, only_unreachable: bool) {
    let screens = screens(cx);
    if screens.is_empty() {
        return;
    }
    let state = cx.global::<AppState>();
    let slots = state.panels.clone();
    let panels = state.config.panels.clone();
    for (i, (slot, mut cfg)) in slots.into_iter().zip(panels).enumerate() {
        let Some((handle, _)) = slot else { continue };
        let Ok(p) = handle.update(cx, |_, window, cx| window_origin(window, cx)) else {
            continue;
        };
        if only_unreachable && reachable(p, &screens) {
            continue;
        }
        cfg.x = None;
        cfg.y = None;
        // A burst of display events must not reopen the same window twice.
        cx.global_mut::<AppState>().panels[i] = None;
        open_panel(i, cfg, Some(handle), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;
    #[test]
    fn keeps_a_negative_display_origin_until_that_screen_is_removed() {
        let primary = Bounds::new(point(px(0.), px(0.)), size(px(1024.), px(768.)));
        let other = Bounds::new(point(px(-1024.), px(0.)), primary.size);
        let cfg = PanelConfig {
            x: Some(-960.),
            y: Some(88.),
            ..Default::default()
        };
        assert_eq!(origin(&cfg, 0, primary, &[primary, other]).x, px(-960.));
        for index in 0..30 {
            assert!(reachable(
                origin(&cfg, index, primary, &[primary]),
                &[primary]
            ));
        }
    }
}
