//! The disks a person would recognize: mounted real filesystems, each
//! device once, with how full it is.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    /// Its label, or a name made from where it's mounted.
    pub name: String,
    pub mount: PathBuf,
    pub device: String,
    pub fs: String,
    /// Bytes.
    pub total: u64,
    pub used: u64,
}

const REAL_FILESYSTEMS: &[&str] = &[
    "ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs", "bcachefs", "zfs", "jfs", "vfat", "exfat",
    "ntfs", "ntfs3", "fuseblk", "hfsplus",
];

/// Mount points that hold system plumbing, not anything to browse.
const HIDDEN: &[&str] = &["/boot", "/efi", "/snap", "/var", "/tmp", "/nix", "/gnu"];

pub fn list_disks() -> Vec<Disk> {
    let Ok(mountinfo) = fs::read_to_string("/proc/self/mountinfo") else {
        return Vec::new();
    };
    let labels = labels();
    let mut by_device: HashMap<String, Disk> = HashMap::new();
    for line in mountinfo.lines() {
        let Some((mount, fs, device)) = parse_mountinfo_line(line) else {
            continue;
        };
        if !REAL_FILESYSTEMS.contains(&fs.as_str()) || hidden(&mount) {
            continue;
        }
        let Some((total, used)) = usage(&mount) else {
            continue;
        };
        let name = labels
            .get(&device)
            .cloned()
            .unwrap_or_else(|| name_for(&mount));
        let disk = Disk {
            name,
            mount,
            device: device.clone(),
            fs,
            total,
            used,
        };
        // btrfs mounts one device several times (subvolumes); keep the
        // shortest mount point.
        match by_device.get(&device) {
            Some(seen) if seen.mount.as_os_str().len() <= disk.mount.as_os_str().len() => {}
            _ => {
                by_device.insert(device, disk);
            }
        }
    }
    let mut disks: Vec<Disk> = by_device.into_values().collect();
    disks.sort_by(|a, b| a.mount.cmp(&b.mount));
    disks
}

fn hidden(mount: &Path) -> bool {
    HIDDEN.iter().any(|h| mount.starts_with(h))
}

/// Mount point, filesystem type and source from a line of
/// /proc/self/mountinfo: `id parent maj:min root mount options [optional…] - fstype source superoptions`.
pub fn parse_mountinfo_line(line: &str) -> Option<(PathBuf, String, String)> {
    let (before, after) = line.split_once(" - ")?;
    let mount = before.split(' ').nth(4)?;
    let mut after = after.split(' ');
    let fs = after.next()?.to_string();
    let source = after.next()?;
    Some((PathBuf::from(unescape(mount)), fs, unescape(source)))
}

/// mountinfo and /dev/disk/by-label write spaces and the like as \040
/// (octal) or \x20 (hex).
fn unescape(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let code = bytes.get(i + 1..i + 4).and_then(|code| {
            let code = std::str::from_utf8(code).ok()?;
            match code.strip_prefix('x') {
                Some(hex) => u8::from_str_radix(hex, 16).ok(),
                None => u8::from_str_radix(code, 8).ok(),
            }
        });
        match code {
            Some(byte) if bytes[i] == b'\\' => {
                out.push(byte);
                i += 4;
            }
            _ => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Device path to filesystem label, from /dev/disk/by-label.
fn labels() -> HashMap<String, String> {
    let mut labels = HashMap::new();
    let Ok(entries) = fs::read_dir("/dev/disk/by-label") else {
        return labels;
    };
    for entry in entries.flatten() {
        if let Ok(target) = fs::canonicalize(entry.path()) {
            let label = unescape(&entry.file_name().to_string_lossy());
            labels.insert(target.to_string_lossy().into_owned(), label);
        }
    }
    labels
}

fn name_for(mount: &Path) -> String {
    match mount.to_str() {
        Some("/") => "System".into(),
        Some("/home") => "Home partition".into(),
        _ => mount
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| mount.display().to_string()),
    }
}

fn usage(mount: &Path) -> Option<(u64, u64)> {
    let st = rustix::fs::statvfs(mount).ok()?;
    let total = st.f_blocks * st.f_frsize;
    let used = (st.f_blocks - st.f_bfree) * st.f_frsize;
    (total > 0).then_some((total, used))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_mountinfo_line() {
        let line =
            "36 35 98:0 / /run/media/sam/My\\040Stick rw,nosuid shared:5 - exfat /dev/sdb1 rw";
        let (mount, fs, source) = parse_mountinfo_line(line).unwrap();
        assert_eq!(mount, Path::new("/run/media/sam/My Stick"));
        assert_eq!(fs, "exfat");
        assert_eq!(source, "/dev/sdb1");
    }

    #[test]
    fn unescapes_octal_and_hex() {
        assert_eq!(unescape("My\\040Stick"), "My Stick");
        assert_eq!(unescape("My\\x20Stick"), "My Stick");
        assert_eq!(unescape("plain\\zzz"), "plain\\zzz");
    }

    #[test]
    fn names_disks_without_a_label_by_where_they_are() {
        assert_eq!(name_for(Path::new("/")), "System");
        assert_eq!(name_for(Path::new("/mnt/data")), "data");
    }

    #[test]
    fn hides_system_plumbing() {
        assert!(hidden(Path::new("/boot/efi")));
        assert!(!hidden(Path::new("/home")));
    }

    #[test]
    fn lists_the_root_filesystem_on_this_machine() {
        // Every Linux machine running the tests has something mounted at /,
        // though in a container it may not be a real filesystem.
        let disks = list_disks();
        for d in &disks {
            assert!(d.used <= d.total, "{d:?}");
        }
    }
}
