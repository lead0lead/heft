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

/// Whether the desktop prefers dark, from the portal's appearance setting:
/// 1 is dark, 2 light, 0 no preference (None, as when there's no portal).
pub fn prefers_dark() -> Option<bool> {
    let output = Command::new("busctl")
        .args([
            "--user",
            "call",
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
            "ReadOne",
            "ss",
            "org.freedesktop.appearance",
            "color-scheme",
        ])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    // The reply looks like "v u 1".
    match String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .last()?
    {
        "1" => Some(true),
        "2" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_uris_like_glib() {
        assert_eq!(
            file_uri(Path::new("/home/sam/My Photos/a+b.jpg")),
            "file:///home/sam/My%20Photos/a+b.jpg"
        );
        assert_eq!(file_uri(Path::new("/tmp/ä")), "file:///tmp/%C3%A4");
    }
}
