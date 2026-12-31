//! Where the panel and Analytics windows go: bottom-right or centered on the
//! primary monitor, placed again while the window manager settles, and a
//! dragged panel kept where the user put it.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{PhysicalPosition, WebviewWindow};

use super::in_analytics;
use super::rules::{
    best_overlap, bottom_right_target, clamp_into, panel_height_cap, usable_rect, Place, Rect,
};

/// Cancels in-flight delayed panel snaps so a user drag is not yanked back.
pub(super) static CANCEL_PANEL_SNAP: AtomicBool = AtomicBool::new(false);

/// Bumps so older delayed-snap threads exit when a newer fit/show schedules.
static PANEL_SNAP_GEN: AtomicU64 = AtomicU64::new(0);

/// The user dragged the panel: for the rest of the session it stays where they
/// put it, through tab changes, Analytics and hide/show. Its spot is the top-left
/// corner in physical pixels, read once the window is at rest after the drag.
static PANEL_MOVED: AtomicBool = AtomicBool::new(false);
static PANEL_SPOT: Mutex<Option<(i32, i32)>> = Mutex::new(None);

fn primary_monitor(window: &WebviewWindow) -> tauri::Result<tauri::Monitor> {
    window
        .primary_monitor()?
        .or(window.current_monitor()?)
        .ok_or_else(|| tauri::Error::WindowNotFound)
}

/// The part of a monitor the panel may use, in physical pixels: the work area
/// the system reports, less the space Hyprland reserves for bars (#95).
fn usable_area(monitor: &tauri::Monitor) -> Rect {
    let (pos, size, scale) = (monitor.position(), monitor.size(), monitor.scale_factor());
    let full = (pos.x, pos.y, size.width, size.height);
    let work = monitor.work_area();
    let work = (
        work.position.x,
        work.position.y,
        work.size.width,
        work.size.height,
    );
    let logical = (
        (f64::from(pos.x) / scale.max(0.1)).round() as i32,
        (f64::from(pos.y) / scale.max(0.1)).round() as i32,
    );
    let reserved = super::hypr::reserved(monitor.name().map(String::as_str), logical);
    usable_rect(full, work, reserved, scale)
}

/// Every monitor's usable area and scale, the primary one first.
pub(super) fn screens(window: &WebviewWindow) -> Vec<(Rect, f64)> {
    let primary = primary_monitor(window).ok();
    let others = window.available_monitors().unwrap_or_default();
    primary
        .iter()
        .chain(&others)
        .map(|m| (usable_area(m), m.scale_factor()))
        .collect()
}

/// The tallest the panel may be (logical pixels) on the monitor it goes to:
/// a dragged panel's own monitor, else the primary one (#95).
pub(crate) fn panel_cap(window: &WebviewWindow) -> f64 {
    let monitor = if PANEL_MOVED.load(Ordering::SeqCst) {
        window.current_monitor().ok().flatten()
    } else {
        None
    };
    match monitor.map_or_else(|| primary_monitor(window).ok(), Some) {
        Some(m) => panel_height_cap(usable_area(&m).3, m.scale_factor()),
        None => 900.0,
    }
}

/// Place the window at the bottom-right of the primary (main) monitor's usable area.
pub(crate) fn position_bottom_right(window: &WebviewWindow) -> tauri::Result<()> {
    let monitor = primary_monitor(window)?;
    let (ux, uy, uw, uh) = usable_area(&monitor);
    let origin = monitor.position();
    let screen = monitor.size();
    let scale = monitor.scale_factor();
    let win = window.outer_size()?;
    let win_scale = window.scale_factor().unwrap_or(scale);

    let Some((x, y)) = bottom_right_target(
        (ux, uy),
        (uw, uh),
        scale,
        (win.width, win.height),
        win_scale,
    ) else {
        let (w, h) = (win.width, win.height);
        log!("[tokai] panel position skipped: unstable size {w}x{h} at scale {win_scale:.2}");
        return Err(tauri::Error::WindowNotFound);
    };
    log!(
        "[tokai] panel bottom-right monitor=({},{}) screen={}x{} usable=({ux},{uy}) {uw}x{uh} win={}x{} -> ({x},{y}) scale={scale:.2}",
        origin.x, origin.y, screen.width, screen.height, win.width, win.height
    );
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok(())
}

pub(super) fn position_center_monitor(window: &WebviewWindow) -> tauri::Result<()> {
    let monitor = primary_monitor(window)?;
    let origin = monitor.position();
    let screen = monitor.size();
    let win = window.outer_size()?;

    if win.width == 0 || win.height == 0 {
        return Err(tauri::Error::WindowNotFound);
    }

    let x = origin.x + (screen.width as i32 - win.width as i32) / 2;
    let y = origin.y + (screen.height as i32 - win.height as i32) / 2;
    let (ox, oy) = (origin.x, origin.y);
    log!("[tokai] analytics center monitor=({ox},{oy}) -> ({x},{y})");
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok(())
}

/// Re-applies a placement a few times while the window manager settles. A
/// user drag (`cancel_panel_snap`) or a newer placement stops it, so a moved
/// panel or Analytics window stays where the user put it.
pub(super) fn schedule_reposition(window: WebviewWindow, place: Place) {
    let kind = place.name();
    while_settling(window, kind, move |win| {
        if let Err(err) = place_window(win, place) {
            log!("[tokai] delayed {kind} position skipped: {err}");
        }
    });
}

/// Maximizes Analytics as soon as it can be, once. GTK makes the window
/// resizable a moment after it is asked to; maximized before that, it goes
/// back to a fixed size and drops out of maximized.
pub(super) fn schedule_maximize(window: WebviewWindow) {
    let done = AtomicBool::new(false);
    while_settling(window, "analytics", move |win| {
        let ready = win.is_resizable().unwrap_or(true);
        if ready && !done.swap(true, Ordering::SeqCst) {
            let _ = win.maximize();
        }
    });
}

/// Runs `step` on the main thread a few times while the window manager
/// settles, until a drag or a newer placement takes over.
fn while_settling(
    window: WebviewWindow,
    kind: &'static str,
    step: impl Fn(&WebviewWindow) + Send + Sync + 'static,
) {
    CANCEL_PANEL_SNAP.store(false, Ordering::SeqCst);
    let gen = PANEL_SNAP_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let superseded = move || {
        CANCEL_PANEL_SNAP.load(Ordering::SeqCst) || PANEL_SNAP_GEN.load(Ordering::SeqCst) != gen
    };
    let step = Arc::new(step);

    std::thread::spawn(move || {
        for delay_ms in [80_u64, 200, 450] {
            std::thread::sleep(Duration::from_millis(delay_ms));
            if superseded() {
                log!("[tokai] delayed {kind} position cancelled");
                return;
            }
            let (win, step) = (window.clone(), Arc::clone(&step));
            let _ = window.run_on_main_thread(move || {
                if !superseded() {
                    step(&win);
                }
            });
        }
    });
}

/// Stop delayed placements (hide, Analytics, a drag).
pub(crate) fn cancel_panel_snap() {
    CANCEL_PANEL_SNAP.store(true, Ordering::SeqCst);
}

/// The user starts dragging a window. For the panel, later placements keep it
/// where the drag ends; a moved Analytics window leaves the panel's spot alone.
pub(crate) fn panel_dragged() {
    cancel_panel_snap();
    if in_analytics() {
        return;
    }
    PANEL_MOVED.store(true, Ordering::SeqCst);
    *spot() = None;
}

fn spot() -> std::sync::MutexGuard<'static, Option<(i32, i32)>> {
    PANEL_SPOT.lock().unwrap_or_else(|p| p.into_inner())
}

/// Read a dragged panel's spot once it is at rest: on the first fit, hide or
/// Analytics after the drag, before Tokai moves or resizes the window.
pub(super) fn remember_spot(window: &WebviewWindow) {
    if !PANEL_MOVED.load(Ordering::SeqCst) || in_analytics() {
        return;
    }
    let mut spot = spot();
    if spot.is_none() {
        *spot = window.outer_position().ok().map(|p| (p.x, p.y));
    }
}

/// Where the panel goes: its dragged spot, or its home bottom-right.
pub(super) fn panel_place() -> Place {
    match (PANEL_MOVED.load(Ordering::SeqCst), *spot()) {
        (true, Some((x, top))) => Place::Kept { x, top },
        _ => Place::Panel,
    }
}

pub(super) fn place_window(window: &WebviewWindow, place: Place) -> tauri::Result<()> {
    match place {
        Place::Panel => position_bottom_right(window),
        Place::Analytics => position_center_monitor(window),
        Place::AnalyticsAt { x, y } => window.set_position(PhysicalPosition::new(x, y)),
        Place::Kept { x, top } => keep_spot(window, x, top),
    }
}

/// A dragged panel: top-left at its spot, so the header and tabs stay under the
/// pointer while the content grows down, moved only as far as needed to stay on
/// the monitor that holds most of it. That monitor gone: back home, drag forgotten.
fn keep_spot(window: &WebviewWindow, x: i32, top: i32) -> tauri::Result<()> {
    let size = window.outer_size()?;
    let screens: Vec<(i32, i32, u32, u32)> = window
        .available_monitors()?
        .iter()
        .map(|m| {
            (
                m.position().x,
                m.position().y,
                m.size().width,
                m.size().height,
            )
        })
        .collect();
    let Some((mx, my, mw, mh)) = best_overlap((x, top, size.width, size.height), &screens) else {
        PANEL_MOVED.store(false, Ordering::SeqCst);
        return position_bottom_right(window);
    };
    let x = clamp_into(x, size.width, mx, mw);
    let y = clamp_into(top, size.height, my, mh);
    window.set_position(PhysicalPosition::new(x, y))
}
