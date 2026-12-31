//! Codex installed inside WSL, seen from Tokai on Windows. Codex in a WSL
//! distro keeps its own `~/.codex` there, not shared with Windows (OpenAI's
//! Windows docs), so a Windows Tokai would find nothing in
//! `%USERPROFILE%\.codex`.
//!
//! Only distros that are already running are looked at (`wsl.exe --list
//! --running --quiet`): opening `\\wsl$\<distro>` starts a stopped one, and
//! Tokai never starts anything. The answer is kept for five minutes so
//! `wsl.exe` is not run on every refresh. Read-only, like every sign-in.

use std::path::{Path, PathBuf};

/// The distro a Codex folder sits in, when it is a WSL path.
pub(super) fn distro_of(path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    let rest = text
        .strip_prefix(r"\\wsl$\")
        .or_else(|| text.strip_prefix(r"\\wsl.localhost\"))?;
    rest.split('\\')
        .next()
        .filter(|d| !d.is_empty())
        .map(str::to_string)
}

/// A signed-in Codex folder in a running distro, when there is one.
#[cfg(windows)]
pub(super) fn signed_in_home() -> Option<PathBuf> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    static CACHE: Mutex<Option<(Instant, Option<PathBuf>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((at, found)) = cache.as_ref() {
        if at.elapsed() < Duration::from_secs(300) {
            return found.clone();
        }
    }
    let found = running_distros().into_iter().find_map(|distro| {
        let root = PathBuf::from(format!(r"\\wsl$\{distro}"));
        let mut homes: Vec<PathBuf> = std::fs::read_dir(root.join("home"))
            .map(|entries| entries.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        homes.push(root.join("root"));
        homes
            .into_iter()
            .map(|home| home.join(".codex"))
            .find(|dir| dir.join("auth.json").is_file())
    });
    *cache = Some((Instant::now(), found.clone()));
    found
}

#[cfg(not(windows))]
pub(super) fn signed_in_home() -> Option<PathBuf> {
    None
}

/// Running distros' names. Nothing when WSL is not installed or does not
/// answer within a few seconds.
#[cfg(windows)]
fn running_distros() -> Vec<String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Ok(mut child) = Command::new("wsl.exe")
        .args(["--list", "--running", "--quiet"])
        .env("WSL_UTF8", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    else {
        return Vec::new();
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                return Vec::new();
            }
        }
    }
    let mut out = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = std::io::Read::read_to_end(&mut stdout, &mut out);
    }
    distro_names(&out)
}

/// `wsl.exe` writes UTF-16LE unless `WSL_UTF8` is honored; read either.
#[cfg(any(windows, test))]
fn distro_names(out: &[u8]) -> Vec<String> {
    let text = if out.len() > 1 && out.iter().skip(1).step_by(2).all(|b| *b == 0) {
        let units: Vec<u16> = out
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(out).into_owned()
    };
    text.lines()
        .map(|line| line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}'))
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_distro_names_in_either_encoding() {
        assert_eq!(distro_names(b"Ubuntu\r\nDebian\r\n"), ["Ubuntu", "Debian"]);
        let utf16: Vec<u8> = "Ubuntu-24.04\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(distro_names(&utf16), ["Ubuntu-24.04"]);
        assert!(distro_names(b"").is_empty());
    }

    /// This computer's WSL, for real (TOKAI_LIVE_TESTS=1, Windows): running
    /// distros and whether one holds a signed-in Codex. Never the sign-in.
    #[cfg(windows)]
    #[test]
    fn finds_codex_in_this_computers_running_distros() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        log!("wsl running distros: {:?}", running_distros());
        log!(
            "wsl codex: {:?}",
            signed_in_home().as_deref().and_then(distro_of)
        );
    }

    #[test]
    fn names_the_distro_of_a_wsl_path() {
        let path = Path::new(r"\\wsl$\Ubuntu\home\dev\.codex");
        assert_eq!(distro_of(path).as_deref(), Some("Ubuntu"));
        let path = Path::new(r"\\wsl.localhost\Debian\root\.codex");
        assert_eq!(distro_of(path).as_deref(), Some("Debian"));
        assert_eq!(distro_of(Path::new(r"C:\Users\dev\.codex")), None);
    }
}
