//! Pure window decisions: where the panel goes, what size it keeps, what a
//! focus change does and the X11 shape rows. No window handles, so all of it
//! is unit tested here.

use super::{MARGIN_LOGICAL, PANEL_HEIGHT, PANEL_WIDTH};

/// Bottom-right corner position on a monitor, in its pixels. The window size is
/// in the pixels of the monitor it is on now (`win_scale`), which can differ.
/// None for first-map garbage sizes, so the panel does not flash mid-screen.
pub(super) fn bottom_right_target(
    origin: (i32, i32),
    screen: (u32, u32),
    scale: f64,
    win: (u32, u32),
    win_scale: f64,
) -> Option<(i32, i32)> {
    if win.0 == 0 || win.1 == 0 {
        return None;
    }
    // The size it will have on the target monitor.
    let to_target = |px: u32| (f64::from(px) / win_scale.max(0.1) * scale).round() as u32;
    let win = (to_target(win.0), to_target(win.1));
    // Height is content-driven, so only guard width + a coarse min height.
    let expected_w = (PANEL_WIDTH * scale).round() as u32;
    if win.0 > expected_w + 120 || win.1 < 200 {
        return None;
    }
    let margin = (MARGIN_LOGICAL * scale).round() as i32;
    let x = origin.0 + screen.0 as i32 - win.0 as i32 - margin;
    let y = origin.1 + screen.1 as i32 - win.1 as i32 - margin;
    Some((x.max(origin.0), y.max(origin.1)))
}

/// What `show_panel` restores.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ShowRoute {
    /// Analytics was hidden by the tray or shortcut: bring it back as it was.
    Analytics,
    /// The panel at its fitted height.
    KeepPanel,
    /// The panel at its default size.
    ResetPanel,
}

pub(super) fn show_route(analytics: bool, height_px: u32, scale: f64) -> ShowRoute {
    let logical_h = f64::from(height_px) / scale.max(0.1);
    if analytics {
        ShowRoute::Analytics
    } else if (300.0..=1000.0).contains(&logical_h) {
        ShowRoute::KeepPanel
    } else {
        ShowRoute::ResetPanel
    }
}

/// Where a delayed placement puts the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// Bottom-right of the primary monitor (the panel's home).
    Panel,
    /// Centered on the primary monitor.
    Analytics,
    /// Analytics where it was left (#176): its top-left corner, physical px.
    AnalyticsAt { x: i32, y: i32 },
    /// A dragged panel: its top-left corner at (`x`, `top`), physical px.
    Kept { x: i32, top: i32 },
}

impl Place {
    pub(super) fn name(self) -> &'static str {
        match self {
            Place::Analytics | Place::AnalyticsAt { .. } => "analytics",
            Place::Panel | Place::Kept { .. } => "panel",
        }
    }
}

/// Start of a span of `len` placed at `start`, moved only as far as needed to
/// lie inside `lo..lo + span` (the start wins when it is longer than the span).
pub(super) fn clamp_into(start: i32, len: u32, lo: i32, span: u32) -> i32 {
    start.min(lo + span as i32 - len as i32).max(lo)
}

/// How many square pixels two areas share.
pub(super) fn overlap_area(a: Rect, b: Rect) -> i64 {
    let shared = |a0: i32, al: u32, b0: i32, bl: u32| {
        i64::from((a0 + al as i32).min(b0 + bl as i32) - a0.max(b0)).max(0)
    };
    shared(a.0, a.2, b.0, b.2) * shared(a.1, a.3, b.1, b.3)
}

/// The screen (x, y, w, h) that holds most of the window, or None when the
/// window is on none of them (its monitor was unplugged).
pub(super) fn best_overlap(
    win: (i32, i32, u32, u32),
    screens: &[(i32, i32, u32, u32)],
) -> Option<(i32, i32, u32, u32)> {
    screens
        .iter()
        .map(|&s| (overlap_area(win, s), s))
        .filter(|&(area, _)| area > 0)
        .max_by_key(|&(area, _)| area)
        .map(|(_, s)| s)
}

/// Height for `enter_panel_mode`: the panel's last fitted height, or the 640
/// default before the first fit (`fit_panel_height` clamps to 380..=900).
pub(super) fn panel_mode_height(last_fit: f64) -> f64 {
    if (380.0..=900.0).contains(&last_fit) {
        last_fit
    } else {
        PANEL_HEIGHT
    }
}

/// What a focus change should do to the quick panel.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum FocusAction {
    Nothing,
    /// Focused again after a hide, by a route other than `show_panel` (the dock,
    /// Alt+Tab, a click): the panel is visible, so it is no longer dismissed.
    Restored,
    /// Focus left an unpinned panel: fold it away.
    Hide,
    /// Focus left during the show grace period (map/show flickers focus).
    GraceIgnored,
    /// Focus left before the pointer ever reached the panel (`waits_for_visit`):
    /// on a compositor where focus follows the mouse (#95), crossing other
    /// windows on the way must not fold it; at launch, a window manager taking
    /// focus must not fold a panel nobody has seen.
    NotVisited,
}

#[allow(
    clippy::fn_params_excessive_bools,
    reason = "a pure truth table over six independent window flags"
)]
pub(super) fn focus_action(
    focused: bool,
    pinned: bool,
    dismissed: bool,
    in_grace: bool,
    analytics: bool,
    waiting_visit: bool,
) -> FocusAction {
    if focused {
        return if dismissed {
            FocusAction::Restored
        } else {
            FocusAction::Nothing
        };
    }
    // Auto-hide is a quick-panel behavior; the Analytics window stays.
    if pinned || dismissed || analytics {
        return FocusAction::Nothing;
    }
    if in_grace {
        return FocusAction::GraceIgnored;
    }
    if waiting_visit {
        return FocusAction::NotVisited;
    }
    FocusAction::Hide
}

/// One-pixel rows (and a middle block) covering a rounded rectangle, for an X11
/// window shape. Corners are stepped per row, which at a 20px radius reads as a
/// clean curve.
#[cfg(any(test, target_os = "linux"))]
pub(super) fn rounded_rect_rows(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    r: i32,
) -> Vec<(i32, i32, i32, i32)> {
    if w <= 0 || h <= 0 {
        return Vec::new();
    }
    let r = r.clamp(0, w.min(h) / 2);
    let mut rows = Vec::with_capacity(2 * r as usize + 1);
    for dy in 0..r {
        let fy = f64::from(r) - f64::from(dy) - 0.5;
        let inset = (f64::from(r) - (f64::from(r * r) - fy * fy).max(0.0).sqrt()).round() as i32;
        rows.push((x + inset, y + dy, w - 2 * inset, 1));
        rows.push((x + inset, y + h - 1 - dy, w - 2 * inset, 1));
    }
    if h > 2 * r {
        rows.push((x, y + r, w, h - 2 * r));
    }
    rows
}

/// Who manages Tokai's XWayland window, from the session (#93, #95).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Compositor {
    /// An X11 session, or GNOME (Mutter) or KDE (KWin) on Wayland: the window
    /// is clipped to its X11 shape, and focus moves on a click.
    Full,
    /// Any other Wayland compositor (Hyprland, Sway and the rest of wlroots):
    /// it draws an XWayland window's whole rectangle, so a shape's cut-away
    /// corners show black, and by default focus follows the mouse.
    Bare,
}

/// An unknown compositor counts as `Bare`: square corners, never black ones,
/// and a panel that does not vanish while the mouse crosses other windows.
pub(super) fn compositor(wayland_session: bool, current_desktop: Option<&str>) -> Compositor {
    let full = !wayland_session
        || current_desktop.is_some_and(|desktops| {
            desktops
                .split(':')
                .map(|d| d.trim().to_ascii_uppercase())
                .any(|d| d == "GNOME" || d == "KDE")
        });
    if full {
        Compositor::Full
    } else {
        Compositor::Bare
    }
}

/// Focus loss waits until the pointer has been over the panel: always on a
/// `Bare` compositor (focus follows the mouse, #95), and on any desktop for the
/// panel shown at launch. Nobody asked for that one, so a window manager or
/// desktop that starts after Tokai and takes focus must not fold it unseen
/// (without a tray it would only minimize).
pub(super) fn waits_for_visit(
    compositor: Compositor,
    shown_at_launch: bool,
    visited: bool,
) -> bool {
    !visited && (compositor == Compositor::Bare || shown_at_launch)
}

/// A monitor area in physical pixels: x, y, width, height.
pub(super) type Rect = (i32, i32, u32, u32);

/// The part of a monitor the panel may use (#95): the work area the system
/// reports, less the space the compositor reserves for bars (`reserved`: left,
/// top, right, bottom in logical pixels; Hyprland's XWayland publishes no work
/// area). A work area that is empty or outside the monitor counts as the whole monitor.
pub(super) fn usable_rect(full: Rect, work: Rect, reserved: Option<[i32; 4]>, scale: f64) -> Rect {
    let inside = |r: Rect| {
        r.2 > 0
            && r.3 > 0
            && r.0 >= full.0
            && r.1 >= full.1
            && i64::from(r.0) + i64::from(r.2) <= i64::from(full.0) + i64::from(full.2)
            && i64::from(r.1) + i64::from(r.3) <= i64::from(full.1) + i64::from(full.3)
    };
    let base = if inside(work) { work } else { full };
    let Some([left, top, right, bottom]) = reserved else {
        return base;
    };
    let px = |v: i32| (f64::from(v.max(0)) * scale).round() as i64;
    let (fx, fy) = (i64::from(full.0), i64::from(full.1));
    let (fr, fb) = (fx + i64::from(full.2), fy + i64::from(full.3));
    let (x0, y0) = (
        i64::from(base.0).max(fx + px(left)),
        i64::from(base.1).max(fy + px(top)),
    );
    let x1 = (i64::from(base.0) + i64::from(base.2)).min(fr - px(right));
    let y1 = (i64::from(base.1) + i64::from(base.3)).min(fb - px(bottom));
    if x1 <= x0 || y1 <= y0 {
        return base;
    }
    (x0 as i32, y0 as i32, (x1 - x0) as u32, (y1 - y0) as u32)
}

/// The tallest the panel may be on a usable area `height_px` tall: room for a
/// margin above and below (#95), never under 380 or over 900 logical pixels.
pub(super) fn panel_height_cap(height_px: u32, scale: f64) -> f64 {
    let logical = f64::from(height_px) / scale.max(0.1);
    (logical - 2.0 * MARGIN_LOGICAL).clamp(380.0, 900.0)
}

#[cfg(test)]
mod tests {
    use super::{
        best_overlap, bottom_right_target, clamp_into, compositor, focus_action, panel_height_cap,
        panel_mode_height, rounded_rect_rows, show_route, usable_rect, waits_for_visit, Compositor,
        FocusAction, ShowRoute, PANEL_HEIGHT,
    };

    #[test]
    fn only_x11_gnome_and_kde_count_as_full_compositors() {
        use Compositor::{Bare, Full};
        // An X11 session clips to the shape whatever the desktop.
        assert_eq!(compositor(false, None), Full);
        assert_eq!(compositor(false, Some("i3")), Full);
        // Wayland: Mutter and KWin manage XWayland windows themselves.
        assert_eq!(compositor(true, Some("GNOME")), Full);
        assert_eq!(compositor(true, Some("ubuntu:GNOME")), Full);
        assert_eq!(compositor(true, Some("KDE")), Full);
        // wlroots compositors and anything unknown: square panel (#93), hide after a visit (#95).
        assert_eq!(compositor(true, Some("Hyprland")), Bare);
        assert_eq!(compositor(true, Some("sway")), Bare);
        assert_eq!(compositor(true, Some("niri")), Bare);
        assert_eq!(compositor(true, None), Bare);
        assert_eq!(compositor(true, Some("")), Bare);
    }

    #[test]
    fn usable_area_leaves_out_bars() {
        let full = (0, 0, 1366, 768);
        // No work area and nothing reserved: the whole monitor.
        assert_eq!(usable_rect(full, (0, 0, 0, 0), None, 1.0), full);
        // GNOME's top bar comes in the work area.
        assert_eq!(
            usable_rect(full, (0, 32, 1366, 736), None, 1.0),
            (0, 32, 1366, 736)
        );
        // Hyprland: no work area, a 34 px bar reserved on top (#95).
        assert_eq!(
            usable_rect(full, full, Some([0, 34, 0, 0]), 1.0),
            (0, 34, 1366, 734)
        );
        // Reserved space is logical: twice as many pixels at scale 2.
        let hidpi = (1920, 0, 2880, 1800);
        assert_eq!(
            usable_rect(hidpi, hidpi, Some([0, 30, 0, 0]), 2.0),
            (1920, 60, 2880, 1740)
        );
        // Both: the tighter of the two on each side.
        assert_eq!(
            usable_rect(full, (0, 40, 1366, 728), Some([0, 34, 0, 20]), 1.0),
            (0, 40, 1366, 708)
        );
        // Nonsense is ignored: a work area outside the monitor, a reservation bigger than it.
        assert_eq!(usable_rect(full, (2000, 0, 100, 100), None, 1.0), full);
        assert_eq!(usable_rect(full, full, Some([0, 900, 0, 0]), 1.0), full);
    }

    #[test]
    fn the_panel_fits_a_short_screen() {
        // 1366x768 with a 34 px bar: 734 usable, a 16 px margin above and below.
        assert!((panel_height_cap(734, 1.0) - 702.0).abs() < 1e-9);
        // Tall screens keep the old 900 limit; tiny ones the 380 floor.
        assert!((panel_height_cap(2000, 1.0) - 900.0).abs() < 1e-9);
        assert!((panel_height_cap(300, 1.0) - 380.0).abs() < 1e-9);
        // Physical pixels at scale 2.
        assert!((panel_height_cap(1468, 2.0) - 702.0).abs() < 1e-9);
    }

    #[test]
    fn rounded_rect_covers_the_middle_and_narrows_at_the_corners() {
        let rows = rounded_rect_rows(4, 4, 376, 700, 20);
        // Middle block spans the full width between the corner rows.
        assert!(rows.contains(&(4, 24, 376, 660)));
        // The first row is inset the most, the last corner row hardly at all.
        let top = rows.iter().find(|r| r.1 == 4).unwrap();
        let near_middle = rows.iter().find(|r| r.1 == 23).unwrap();
        assert!(top.0 > near_middle.0 && top.2 < near_middle.2);
        // Top and bottom corners mirror each other.
        let bottom = rows.iter().find(|r| r.1 == 4 + 700 - 1).unwrap();
        assert_eq!((top.0, top.2), (bottom.0, bottom.2));
        // Every pixel row of the rectangle is covered exactly once.
        let covered: i32 = rows.iter().map(|r| r.3).sum();
        assert_eq!(covered, 700);
    }

    #[test]
    fn rounded_rect_handles_tiny_and_empty_sizes() {
        assert!(rounded_rect_rows(0, 0, 0, 10, 20).is_empty());
        let rows = rounded_rect_rows(0, 0, 10, 10, 20); // radius clamps to 5
        assert_eq!(rows.iter().map(|r| r.3).sum::<i32>(), 10);
    }

    #[test]
    fn bottom_right_uses_the_target_monitor_scale() {
        // Same scale: 384x640 panel on a 1920x1080 monitor.
        assert_eq!(
            bottom_right_target((0, 0), (1920, 1080), 1.0, (384, 640), 1.0),
            Some((1520, 424))
        );
        // The panel sits on a 2x monitor (768x1280 px) and goes back to the 1x primary.
        assert_eq!(
            bottom_right_target((0, 0), (1920, 1080), 1.0, (768, 1280), 2.0),
            Some((1520, 424))
        );
        // The reverse: on a 1x monitor (384x640 px), placed on a 2x primary.
        assert_eq!(
            bottom_right_target((0, 0), (3840, 2160), 2.0, (384, 640), 1.0),
            Some((3840 - 768 - 32, 2160 - 1280 - 32))
        );
        // Analytics-sized or unmapped frames are skipped.
        assert_eq!(
            bottom_right_target((0, 0), (1920, 1080), 1.0, (1120, 760), 1.0),
            None
        );
        assert_eq!(
            bottom_right_target((0, 0), (1920, 1080), 1.0, (0, 0), 1.0),
            None
        );
    }

    #[test]
    fn show_restores_the_window_mode_that_was_hidden() {
        // Analytics hidden by the tray or shortcut comes back as Analytics.
        assert_eq!(show_route(true, 760, 1.0), ShowRoute::Analytics);
        assert_eq!(show_route(true, 1520, 2.0), ShowRoute::Analytics);
        // A fitted 900 px panel at 200% keeps its height.
        assert_eq!(show_route(false, 1800, 2.0), ShowRoute::KeepPanel);
        assert_eq!(show_route(false, 640, 1.0), ShowRoute::KeepPanel);
        assert_eq!(show_route(false, 0, 1.0), ShowRoute::ResetPanel);
    }

    #[test]
    fn a_dragged_panel_keeps_its_top_and_stays_on_screen() {
        // Grows down from its top edge (y 100 on a 1080 monitor).
        assert_eq!(clamp_into(100, 520, 0, 1080), 100);
        assert_eq!(clamp_into(100, 900, 0, 1080), 100);
        // Near the bottom: moves up just enough to stay on screen.
        assert_eq!(clamp_into(700, 640, 0, 1080), 440);
        // Dragged partly above or left of the monitor: pulled back inside.
        assert_eq!(clamp_into(-30, 640, 0, 1080), 0);
        // Taller than the monitor: the top stays visible.
        assert_eq!(clamp_into(100, 1200, 0, 1080), 0);
        // A second monitor to the right.
        assert_eq!(clamp_into(3800, 384, 1920, 1920), 3456);
    }

    #[test]
    fn a_dragged_panel_belongs_to_the_monitor_holding_most_of_it() {
        let left = (0, 0, 1920, 1080);
        let right = (1920, 0, 1920, 1080);
        // Straddling the seam, mostly on the right.
        assert_eq!(
            best_overlap((1800, 100, 384, 640), &[left, right]),
            Some(right)
        );
        assert_eq!(
            best_overlap((100, 100, 384, 640), &[left, right]),
            Some(left)
        );
        // The right monitor was unplugged: no home, so the panel goes back bottom-right.
        assert_eq!(best_overlap((2400, 100, 384, 640), &[left]), None);
    }

    #[test]
    fn panel_mode_keeps_the_last_fit_and_defaults_before_one() {
        // No fit yet (bits 0): the default; the panel's fit tightens it after.
        assert_eq!(panel_mode_height(0.0), PANEL_HEIGHT);
        // A fit already applied, even if GTK still reports the Analytics size.
        assert_eq!(panel_mode_height(387.0), 387.0);
        assert_eq!(panel_mode_height(766.0), 766.0);
        assert_eq!(panel_mode_height(380.0), 380.0);
        assert_eq!(panel_mode_height(900.0), 900.0);
        // Outside fit_panel_height's clamp: never a fitted value, so default.
        assert_eq!(panel_mode_height(379.0), PANEL_HEIGHT);
        assert_eq!(panel_mode_height(901.0), PANEL_HEIGHT);
        assert_eq!(panel_mode_height(f64::NAN), PANEL_HEIGHT);
    }

    #[test]
    fn unpinned_panel_hides_when_focus_leaves() {
        assert_eq!(
            focus_action(false, false, false, false, false, false),
            FocusAction::Hide
        );
    }

    #[test]
    fn pinned_panel_and_analytics_stay() {
        assert_eq!(
            focus_action(false, true, false, false, false, false),
            FocusAction::Nothing
        );
        assert_eq!(
            focus_action(false, false, false, false, true, false),
            FocusAction::Nothing
        );
    }

    /// Hyprland, Sway: focus follows the mouse, so the panel waits for the pointer before it folds (#95).
    #[test]
    fn bare_compositor_panel_hides_only_after_a_visit() {
        // The mouse crosses another window on its way to the panel: it stays.
        assert_eq!(
            focus_action(false, false, false, false, false, true),
            FocusAction::NotVisited
        );
        // After the pointer has been over it, leaving folds it as usual.
        assert_eq!(
            focus_action(false, false, false, false, false, false),
            FocusAction::Hide
        );
        // Pinned or Analytics: nothing to wait for.
        assert_eq!(
            focus_action(false, true, false, false, false, true),
            FocusAction::Nothing
        );
    }

    /// A window manager that starts after Tokai takes focus: the launch panel
    /// stays until the pointer has been over it (AppImageHub's test, where
    /// IceWM starts after the app and the panel minimized before the screenshot).
    #[test]
    fn launch_panel_waits_for_a_visit_on_any_desktop() {
        use Compositor::{Bare, Full};
        assert!(waits_for_visit(Full, true, false));
        assert!(
            !waits_for_visit(Full, true, true),
            "after a visit it folds as usual"
        );
        // Shown by the user (shortcut, tray, second launch): folds at once on Full.
        assert!(!waits_for_visit(Full, false, false));
        // Bare compositors wait on every show, as before.
        assert!(waits_for_visit(Bare, false, false));
        assert!(waits_for_visit(Bare, true, false));
        assert!(!waits_for_visit(Bare, false, true));
    }

    #[test]
    fn show_grace_ignores_focus_flicker() {
        assert_eq!(
            focus_action(false, false, false, true, false, false),
            FocusAction::GraceIgnored
        );
    }

    /// Hide, restore from the dock, pin, unpin, switch apps: it must hide again.
    #[test]
    fn panel_restored_from_dock_auto_hides_again() {
        let mut dismissed = true; // auto-hidden earlier
        if focus_action(true, false, dismissed, false, false, false) == FocusAction::Restored {
            dismissed = false;
        }
        assert!(
            !dismissed,
            "focus after a restore clears the dismissed flag"
        );
        assert_eq!(
            focus_action(false, false, dismissed, false, false, false),
            FocusAction::Hide
        );
    }
}
