//! One tray icon per tool (Settings → Tray, off by default): a usage ring the
//! panel draws, with the tool's limits atop its menu, greyed out, and on
//! Windows and macOS a hover card (`tip.rs`).
//!
//! While any ring shows, the Tokai icon is hidden; with none it comes back.
//! With the tray icon turned off in Settings (`prefs.rs`) no ring shows; the
//! last rings come back when it is turned on. A ring that goes is hidden, not
//! removed, and shown again when it is back: on Linux a removed tray stays
//! registered under its name, and one built again with that name never shows.
//! Runs on the main thread (a sync command), and touches a tray only when its
//! picture or text changed: on Linux each new icon is a new file. The panel
//! sends a ring's pixels only when its picture changed; the last ones are kept here.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::Deserialize;
use tauri::{
    image::Image,
    menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Wry,
};

use super::{actions_menu, main_icon, on_click, prefs, tip, TRAY_ID};

/// The longest native tooltip, in UTF-16 units (Windows keeps 128 with the closing null).
const TOOLTIP_MAX: usize = 127;

/// A ring from the panel: a square icon and its text.
#[derive(Deserialize, Clone)]
pub(crate) struct Ring {
    /// The tool ("claude", "codex", …).
    id: String,
    /// RGBA pixels, row by row. None: the same picture as the last one sent.
    rgba: Option<Vec<u8>>,
    size: u32,
    lines: Vec<String>,
    /// This tool's hover card (`TrayTip` in `trayRings.ts`).
    tip: serde_json::Value,
}

/// What one ring tray shows now, and the menu lines to swap on a change.
struct Shown {
    rgba: Vec<u8>,
    lines: Vec<String>,
    /// The native tooltip last set (empty: none).
    hover: String,
    /// False while the tool has no ring: the tray is kept, hidden.
    visible: bool,
    menu: Menu<Wry>,
    items: Vec<MenuItem<Wry>>,
}

static SHOWN: Mutex<BTreeMap<String, Shown>> = Mutex::new(BTreeMap::new());
/// The rings the panel last sent, pixels included: shown again when the tray icon comes back.
static LAST: Mutex<Vec<Ring>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn tray_id(tool: &str) -> String {
    format!("{TRAY_ID}-{tool}")
}

/// True while a tool ring is in the tray.
pub(super) fn any() -> bool {
    lock(&SHOWN).values().any(|ring| ring.visible)
}

/// Greyed-out lines plus a separator at the top of `menu`.
fn put_lines(
    app: &AppHandle,
    menu: &Menu<Wry>,
    lines: &[String],
) -> tauri::Result<Vec<MenuItem<Wry>>> {
    let items = lines
        .iter()
        .map(|line| MenuItem::new(app, line, false, None::<&str>))
        .collect::<tauri::Result<Vec<_>>>()?;
    let mut refs: Vec<&dyn IsMenuItem<Wry>> =
        items.iter().map(|i| i as &dyn IsMenuItem<Wry>).collect();
    let separator = PredefinedMenuItem::separator(app)?;
    refs.push(&separator);
    menu.insert_items(&refs, 0)?;
    Ok(items)
}

fn build(app: &AppHandle, ring: &Ring, rgba: Vec<u8>) -> tauri::Result<Shown> {
    let menu = actions_menu(app, &tray_id(&ring.id))?;
    let items = put_lines(app, &menu, &ring.lines)?;
    TrayIconBuilder::with_id(tray_id(&ring.id))
        .icon(Image::new_owned(rgba.clone(), ring.size, ring.size))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            tip::on_hover(tray.app_handle(), &event);
            on_click(tray, &event);
        })
        .build(app)?;
    Ok(Shown {
        rgba,
        lines: ring.lines.clone(),
        hover: String::new(),
        visible: true,
        menu,
        items,
    })
}

fn update(app: &AppHandle, shown: &mut Shown, ring: &Ring, rgba: Vec<u8>) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id(&tray_id(&ring.id)) else {
        return Ok(());
    };
    if !shown.visible {
        tray.set_visible(true)?;
        shown.visible = true;
    }
    if shown.rgba != rgba {
        tray.set_icon(Some(Image::new_owned(rgba.clone(), ring.size, ring.size)))?;
        shown.rgba = rgba;
    }
    if shown.lines.len() == ring.lines.len() {
        // New figures go in the same items. Some Linux tray hosts lose the menu's
        // order when lines are taken out and put in ("Refresh now" below Quit).
        for ((item, old), new) in shown.items.iter().zip(&mut shown.lines).zip(&ring.lines) {
            if old != new {
                item.set_text(new)?;
                old.clone_from(new);
            }
        }
    } else {
        // The old lines and their separator, then the new ones in their place.
        for _ in 0..=shown.items.len() {
            shown.menu.remove_at(0)?;
        }
        shown.items = put_lines(app, &shown.menu, &ring.lines)?;
        shown.lines.clone_from(&ring.lines);
    }
    Ok(())
}

/// Shows exactly these rings, in this order of first appearance; an empty
/// list removes them all and shows the Tokai icon again. False when a ring
/// came without pixels and none are kept for it: the panel sends them all again.
pub(crate) fn set_rings(app: &AppHandle, mut rings: Vec<Ring>) -> bool {
    {
        let last = lock(&LAST);
        for ring in rings.iter_mut().filter(|r| r.rgba.is_none()) {
            ring.rgba = last
                .iter()
                .find(|kept| kept.id == ring.id)
                .and_then(|kept| kept.rgba.clone());
        }
    }
    if rings.iter().any(|r| r.rgba.is_none()) {
        return false;
    }
    lock(&LAST).clone_from(&rings);
    apply(app, &rings);
    true
}

/// The last rings again: the tray icon setting changed.
pub(super) fn reapply(app: &AppHandle) {
    let rings = lock(&LAST).clone();
    apply(app, &rings);
}

/// The pixels as an icon needs them: `size` × `size` RGBA. They come over IPC,
/// and a wrong length would be a broken icon.
fn pixels(ring: &Ring) -> Option<Vec<u8>> {
    let want = (ring.size as usize)
        .checked_mul(ring.size as usize)?
        .checked_mul(4)?;
    ring.rgba.clone().filter(|p| want > 0 && p.len() == want)
}

fn apply(app: &AppHandle, rings: &[Ring]) {
    // Settings turned the tray icon off: no ring either.
    let rings = if prefs::show_icon() { rings } else { &[] };
    tip::set_cards(
        app,
        rings
            .iter()
            .map(|r| (tray_id(&r.id), r.tip.clone()))
            .collect(),
    );
    let mut shown = lock(&SHOWN);
    for (tool, gone) in shown.iter_mut() {
        if gone.visible && !rings.iter().any(|r| &r.id == tool) {
            let id = tray_id(tool);
            tip::forget(app, &id.as_str().into());
            if let Some(tray) = app.tray_by_id(&id) {
                let _ = tray.set_visible(false);
            }
            gone.visible = false;
        }
    }
    for ring in rings {
        let Some(rgba) = pixels(ring) else {
            log!("[tokai] tray ring {}: bad icon size", ring.id);
            continue;
        };
        let result = match shown.get_mut(&ring.id) {
            Some(now) => update(app, now, ring, rgba),
            None => build(app, ring, rgba).map(|now| {
                shown.insert(ring.id.clone(), now);
            }),
        };
        if let Err(err) = result {
            log!("[tokai] tray ring: {err}");
        }
        let hover = native_tooltip(ring);
        if let Some(now) = shown.get_mut(&ring.id).filter(|now| now.hover != hover) {
            if let Some(tray) = app.tray_by_id(&tray_id(&ring.id)) {
                let _ = tray.set_tooltip((!hover.is_empty()).then_some(hover.as_str()));
            }
            now.hover = hover;
        }
    }
    let rings_show = shown.values().any(|ring| ring.visible);
    drop(shown);
    if rings_show {
        tip::ensure_window(app);
    }
    main_icon(app, prefs::show_icon() && !rings_show);
}

/// A ring's native tooltip. Windows and macOS show the hover card instead, so
/// the tooltip is the fallback for when that card's window could not be made.
/// Linux trays show no tooltip: the same lines head the ring's menu.
fn native_tooltip(ring: &Ring) -> String {
    if cfg!(target_os = "linux") || !tip::failed() {
        return String::new();
    }
    fit_tooltip(ring.tip["text"].as_str().unwrap_or("Tokai"))
}

/// As many whole lines of `text` as fit a native tooltip; a first line that is
/// too long alone is cut at a character.
fn fit_tooltip(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let joined = out.encode_utf16().count() + usize::from(!out.is_empty());
        if joined + line.encode_utf16().count() > TOOLTIP_MAX {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    if out.is_empty() {
        let mut units = 0;
        out = text
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take_while(|c| {
                units += c.len_utf16();
                units <= TOOLTIP_MAX
            })
            .collect();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{fit_tooltip, pixels, Ring, TOOLTIP_MAX};

    fn ring(size: u32, rgba: Option<Vec<u8>>) -> Ring {
        Ring {
            id: "codex".into(),
            rgba,
            size,
            lines: Vec::new(),
            tip: serde_json::Value::Null,
        }
    }

    #[test]
    fn pixels_must_match_the_icon_size() {
        assert!(pixels(&ring(2, Some(vec![0; 16]))).is_some());
        assert!(pixels(&ring(2, Some(vec![0; 15]))).is_none());
        assert!(pixels(&ring(0, Some(Vec::new()))).is_none());
        assert!(pixels(&ring(2, None)).is_none());
        // A size whose pixel count overflows is refused, not wrapped.
        assert!(pixels(&ring(u32::MAX, Some(vec![0; 16]))).is_none());
    }

    #[test]
    fn a_tooltip_keeps_whole_lines_within_the_windows_limit() {
        let text = format!("Tokai: Codex\n{}\n{}", "a".repeat(100), "b".repeat(100));
        assert_eq!(
            fit_tooltip(&text),
            format!("Tokai: Codex\n{}", "a".repeat(100))
        );
        assert_eq!(
            fit_tooltip("Tokai: Codex\nWeekly 30%"),
            "Tokai: Codex\nWeekly 30%"
        );
        // One line too long alone: cut at a character, never mid surrogate pair.
        let long = "🟢".repeat(100);
        let cut = fit_tooltip(&long);
        assert_eq!(cut.encode_utf16().count(), TOOLTIP_MAX - 1);
        assert!(cut.chars().all(|c| c == '🟢'));
    }
}
