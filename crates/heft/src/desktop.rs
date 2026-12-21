//! Handing things to the rest of the desktop: opening a file or folder, the
//! portal's "Open with" chooser, showing an item in the file manager, and a
//! terminal in its folder. Each runs in the background and reports failure
//! as text for the app to show.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Starts a program that should outlive nothing here: no output, its own session.
fn launch(command: &mut Command) -> Result<(), String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    command.spawn().map(drop).map_err(|e| e.to_string())
}

/// Opens with the default app; a folder opens in the file manager.
pub fn open(path: &Path) -> Result<(), String> {
    launch(Command::new("xdg-open").arg(path))
}

/// The desktop portal's own app chooser. It takes the file as a
/// descriptor; busctl passes on any of its own, so the file goes in as its
/// standard input, fd 0.
pub fn open_with(path: &Path) -> Result<(), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let output = Command::new("busctl")
        .args([
            "--user",
            "call",
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.OpenURI",
            "OpenFile",
            "sha{sv}",
            "",
            "0",
            "1",
            "ask",
            "b",
            "true",
        ])
        .stdin(Stdio::from(file))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Opens the containing folder with the item selected, where the file
/// manager supports it; otherwise just the containing folder.
pub fn show_in_folder(path: &Path) -> Result<(), String> {
    let uri = file_uri(path);
    let shown = Command::new("dbus-send")
        .args([
            "--session",
            "--type=method_call",
            "--dest=org.freedesktop.FileManager1",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1.ShowItems",
            &format!("array:string:{uri}"),
            "string:",
        ])
        .status()
        .is_ok_and(|s| s.success());
    if shown {
        Ok(())
    } else {
        open(path.parent().unwrap_or(path))
    }
}

/// A terminal in the item's folder: $TERMINAL, then xdg-terminal-exec, then
/// the usual ones.
pub fn terminal(path: &Path) -> Result<(), String> {
    let dir: PathBuf = if path.is_dir() {
        path.to_owned()
    } else {
        path.parent().unwrap_or(path).to_owned()
    };
    let env = std::env::var("TERMINAL").ok();
    let candidates = env.iter().map(String::as_str).chain([
        "xdg-terminal-exec",
        "cosmic-term",
        "gnome-terminal",
        "kgx",
        "konsole",
        "xfce4-terminal",
        "alacritty",
        "kitty",
        "foot",
        "wezterm",
        "xterm",
    ]);
    for t in candidates {
        if on_path(t) {
            return launch(Command::new(t).current_dir(&dir));
        }
    }
    Err("no terminal found; set $TERMINAL".to_owned())
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

/// A file:// URI, escaped the way GLib escapes paths.
pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()/:@&=+$,".contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

/// One of the desktop's settings through the portal, as busctl prints it
/// ("v u 1"), or None when there's no portal or no such setting.
fn portal_setting(namespace: &str, key: &str) -> Option<String> {
    let output = Command::new("busctl")
        .args([
            "--user",
            "call",
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
            "ReadOne",
            "ss",
            namespace,
            key,
        ])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Whether the desktop prefers dark, from the portal's appearance setting:
/// 1 is dark, 2 light, 0 no preference (None, as when there's no portal).
pub fn prefers_dark() -> Option<bool> {
    match portal_setting("org.freedesktop.appearance", "color-scheme")?
        .split_whitespace()
        .last()?
    {
        "1" => Some(true),
        "2" => Some(false),
        _ => None,
    }
}

/// The desktop's accent color, from the portal's appearance setting, which
/// gives it as three fractions; any outside 0 to 1 means there's none.
pub fn accent_color() -> Option<[u8; 3]> {
    parse_accent(&portal_setting(
        "org.freedesktop.appearance",
        "accent-color",
    )?)
}

/// Whether the desktop has animations turned off: GNOME's (and COSMIC's)
/// enable-animations, or KDE's animation speed at instant. There's no
/// shared appearance setting for it yet.
pub fn reduced_motion() -> bool {
    if let Some(reply) = portal_setting("org.gnome.desktop.interface", "enable-animations") {
        return reply.split_whitespace().last() == Some("false");
    }
    portal_setting("org.kde.kdeglobals.KDE", "AnimationDurationFactor")
        .and_then(|reply| reply.split_whitespace().last()?.parse::<f64>().ok())
        .is_some_and(|factor| factor == 0.0)
}

/// The reply looks like "v (ddd) 0.905882 0.611765 0.996078".
fn parse_accent(reply: &str) -> Option<[u8; 3]> {
    let channels: Vec<f64> = reply
        .split_whitespace()
        .skip(2)
        .map(|v| v.parse().ok().filter(|v| (0.0..=1.0).contains(v)))
        .collect::<Option<_>>()?;
    match channels[..] {
        [r, g, b] => Some([r, g, b].map(|v| (v * 255.0).round() as u8)),
        _ => None,
    }
}

/// Moves an item to the desktop's trash (the freedesktop trash, through
/// gio), returning its trash entry for an undo. Only inside the places a
/// person keeps their own files, and never a whole place.
pub fn trash(path: &Path) -> Result<Option<String>, String> {
    let home = std::env::home_dir().ok_or("no home folder")?;
    let roots = [
        home.as_path(),
        Path::new("/mnt"),
        Path::new("/media"),
        Path::new("/run/media"),
    ];
    if !roots.iter().any(|r| path.starts_with(r)) {
        return Err("heft only moves things inside your home folder or a mounted drive".to_owned());
    }
    if roots.contains(&path) || path.parent() == Some(Path::new("/run/media")) {
        return Err("that's a whole place, not an item".to_owned());
    }
    let before = trashed_from(path)?;
    let output = Command::new("gio")
        .arg("trash")
        .arg(path)
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .trim_start_matches("gio: ")
            .to_owned());
    }
    Ok(trashed_from(path)?
        .into_iter()
        .find(|e| !before.contains(e)))
}

/// Puts a trash entry back where it came from.
pub fn restore(entry: &str) -> Result<(), String> {
    let output = Command::new("gio")
        .args(["trash", "--restore", entry])
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .trim_start_matches("gio: ")
            .to_owned())
    }
}

/// trash:/// entries whose original location is `path`.
fn trashed_from(path: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("gio")
        .args(["trash", "--list"])
        .output()
        .map_err(|e| e.to_string())?;
    let wanted = path.to_string_lossy();
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(_, orig)| *orig == wanted)
        .map(|(entry, _)| entry.to_owned())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_to_trash_outside_personal_places_or_a_whole_place() {
        assert!(
            trash(Path::new("/etc/hostname"))
                .unwrap_err()
                .contains("only moves")
        );
        let home = std::env::home_dir().unwrap();
        assert!(trash(&home).unwrap_err().contains("whole place"));
        assert!(
            trash(Path::new("/mnt"))
                .unwrap_err()
                .contains("whole place")
        );
    }

    #[test]
    fn reads_the_accent_color_and_ignores_an_unset_one() {
        assert_eq!(
            parse_accent("v (ddd) 0.905882 0.611765 0.996078\n"),
            Some([231, 156, 254])
        );
        assert_eq!(parse_accent("v (ddd) -1 -1 -1"), None);
        assert_eq!(parse_accent(""), None);
    }

    #[test]
    fn escapes_uris_like_glib() {
        assert_eq!(
            file_uri(Path::new("/home/sam/My Photos/a+b.jpg")),
            "file:///home/sam/My%20Photos/a+b.jpg"
        );
        assert_eq!(file_uri(Path::new("/tmp/ä")), "file:///tmp/%C3%A4");
    }
}
