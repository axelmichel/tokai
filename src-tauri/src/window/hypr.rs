//! The space Hyprland reserves for bars on each monitor (#95). Its XWayland
//! publishes no work area, so GTK reports the whole screen and the panel went
//! under the top bar. Read from Hyprland's own IPC socket (`j/monitors`, the
//! same answer `hyprctl monitors -j` prints) on a background thread, with a
//! timeout, and kept here: placement only reads the last answer, never waits.

use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq)]
struct Monitor {
    name: String,
    /// Top-left in Hyprland's layout (logical pixels).
    x: i32,
    y: i32,
    /// Left, top, right, bottom, in logical pixels.
    reserved: [i32; 4],
}

static MONITORS: Mutex<Vec<Monitor>> = Mutex::new(Vec::new());

fn monitors() -> std::sync::MutexGuard<'static, Vec<Monitor>> {
    MONITORS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Read Hyprland's monitors again in the background. Does nothing outside Hyprland.
pub(super) fn refresh() {
    #[cfg(target_os = "linux")]
    {
        let Some(signature) = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE") else {
            return;
        };
        std::thread::spawn(move || match read(&signature) {
            Some(read) => {
                let mut known = monitors();
                if *known != read {
                    log!(
                        "[tokai] Hyprland reserves {:?}",
                        read.iter()
                            .map(|m| (&m.name, m.reserved))
                            .collect::<Vec<_>>()
                    );
                    *known = read;
                }
            }
            None => log!("[tokai] Hyprland monitors could not be read; using the whole screen"),
        });
    }
}

/// The reserved space on a monitor, found by its name, else by its position in
/// logical pixels, else the only monitor there is. None outside Hyprland.
pub(super) fn reserved(name: Option<&str>, logical_position: (i32, i32)) -> Option<[i32; 4]> {
    let monitors = monitors();
    pick(&monitors, name, logical_position).map(|m| m.reserved)
}

fn pick<'a>(monitors: &'a [Monitor], name: Option<&str>, at: (i32, i32)) -> Option<&'a Monitor> {
    name.and_then(|n| monitors.iter().find(|m| m.name == n))
        .or_else(|| monitors.iter().find(|m| (m.x, m.y) == at))
        .or_else(|| (monitors.len() == 1).then(|| &monitors[0]))
}

#[cfg(target_os = "linux")]
fn read(signature: &std::ffi::OsStr) -> Option<Vec<Monitor>> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::time::Duration;

    // Hyprland 0.40 and later keep the socket in the runtime dir; older ones in /tmp.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("hypr"));
    let socket = runtime
        .into_iter()
        .chain([PathBuf::from("/tmp/hypr")])
        .map(|dir| dir.join(signature).join(".socket.sock"))
        .find(|path| path.exists())?;
    let mut stream = UnixStream::connect(socket).ok()?;
    let timeout = Some(Duration::from_millis(500));
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    stream.write_all(b"j/monitors").ok()?;
    let mut answer = String::new();
    stream.take(1 << 20).read_to_string(&mut answer).ok()?;
    parse(&answer)
}

#[cfg(any(test, target_os = "linux"))]
fn parse(json: &str) -> Option<Vec<Monitor>> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).ok()?;
    let int = |v: &serde_json::Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
    Some(
        list.iter()
            .filter_map(|m| {
                let r = m.get("reserved")?.as_array()?;
                let side = |i: usize| r.get(i).and_then(int).unwrap_or(0);
                Some(Monitor {
                    name: m.get("name")?.as_str()?.to_string(),
                    x: m.get("x").and_then(int).unwrap_or(0),
                    y: m.get("y").and_then(int).unwrap_or(0),
                    reserved: [side(0), side(1), side(2), side(3)],
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::{parse, pick};

    const TWO: &str = r#"[
        {"id": 0, "name": "eDP-1", "x": 0, "y": 0, "width": 1366, "height": 768, "scale": 1.0, "reserved": [0, 34, 0, 0]},
        {"id": 1, "name": "HDMI-A-1", "x": 1366, "y": 0, "width": 1920, "height": 1080, "scale": 1.0, "reserved": [0, 0, 0, 40]}
    ]"#;

    #[test]
    fn reads_reserved_space_per_monitor() {
        let monitors = parse(TWO).unwrap();
        assert_eq!(monitors.len(), 2);
        assert_eq!(
            pick(&monitors, Some("eDP-1"), (9, 9)).unwrap().reserved,
            [0, 34, 0, 0]
        );
        // An unknown name falls back to the position.
        assert_eq!(
            pick(&monitors, Some("XWAYLAND0"), (1366, 0))
                .unwrap()
                .reserved,
            [0, 0, 0, 40]
        );
        // Two monitors, neither matching: no guess.
        assert!(pick(&monitors, None, (5000, 0)).is_none());
    }

    #[test]
    fn one_monitor_is_the_answer_and_garbage_is_none() {
        let one =
            parse(r#"[{"name": "WAYLAND-1", "x": 0, "y": 0, "reserved": [0, 32, 0, 0]}]"#).unwrap();
        assert_eq!(
            pick(&one, Some("other"), (100, 100)).unwrap().reserved,
            [0, 32, 0, 0]
        );
        assert!(parse("not json").is_none());
        assert_eq!(parse("[]").unwrap().len(), 0);
    }
}
