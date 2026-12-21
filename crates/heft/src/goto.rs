//! Typed paths for the path bar: what a typed path means, finishing a
//! folder name on Tab, and which place a path belongs to.

use std::path::{Component, Path, PathBuf};

use crate::picker::Place;

/// A typed path as a full one: `~` is the home folder, and anything not
/// starting with `/` is taken from `base`. `.` and `..` are resolved by name.
pub fn expand(input: &str, base: &Path) -> PathBuf {
    let input = input.trim();
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let path = if input == "~" {
        home
    } else if let Some(rest) = input.strip_prefix("~/") {
        home.join(rest)
    } else {
        base.join(input)
    };
    let mut clean = PathBuf::from("/");
    for c in path.components() {
        match c {
            Component::ParentDir => {
                clean.pop();
            }
            Component::Normal(name) => clean.push(name),
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
        }
    }
    clean
}

/// Finishes the last name of a typed path with the folders that start with
/// it: all of a single match (with a `/` after it), or as much as several
/// matches share. Hidden folders only when the name starts with a dot.
pub fn complete(input: &str, base: &Path) -> Option<String> {
    let (dir, partial) = match input.rfind('/') {
        Some(k) => (&input[..=k], &input[k + 1..]),
        None => ("", input),
    };
    let folder = expand(if dir.is_empty() { "." } else { dir }, base);
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) || e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with(partial) && (partial.starts_with('.') || !n.starts_with('.')))
        .collect();
    names.sort();
    let first = names.first()?;
    if names.len() == 1 {
        return Some(format!("{dir}{first}/"));
    }
    let shared = names.iter().fold(first.as_str(), |shared, n| {
        let len = shared
            .char_indices()
            .zip(n.chars())
            .take_while(|((_, a), b)| a == b)
            .last()
            .map_or(0, |((k, a), _)| k + a.len_utf8());
        &shared[..len]
    });
    (shared.len() > partial.len()).then(|| format!("{dir}{shared}"))
}

/// The place a path is in (the deepest one, so Home wins over the disk it's
/// on), and the names below the place's folder.
pub fn locate(places: &[Place], path: &Path) -> Option<(usize, Vec<String>)> {
    let (i, place) = places
        .iter()
        .enumerate()
        .filter(|(_, p)| path.starts_with(&p.path))
        .max_by_key(|(_, p)| p.path.components().count())?;
    let names = path
        .strip_prefix(&place.path)
        .ok()?
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some((i, names))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picker::places;

    #[test]
    fn expands_home_relative_and_dotted_paths() {
        let base = Path::new("/home/sam/Music");
        let home = std::env::home_dir().unwrap();
        assert_eq!(expand("~", base), home);
        assert_eq!(expand("~/Videos", base), home.join("Videos"));
        assert_eq!(expand("Albums", base), Path::new("/home/sam/Music/Albums"));
        assert_eq!(
            expand("../Videos/./x", base),
            Path::new("/home/sam/Videos/x")
        );
        assert_eq!(expand("/mnt/games/", base), Path::new("/mnt/games"));
    }

    #[test]
    fn completes_folder_names() {
        let dir = std::env::temp_dir().join(format!("heft-complete-{}", std::process::id()));
        for name in ["Photos", "Phones", "Music", ".cache"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        std::fs::write(dir.join("Photo.txt"), "").unwrap();
        let typed = |s: &str| format!("{}/{s}", dir.display());
        assert_eq!(
            complete(&typed("Mu"), Path::new("/")),
            Some(typed("Music/"))
        );
        assert_eq!(complete(&typed("P"), Path::new("/")), Some(typed("Pho")));
        assert_eq!(complete(&typed("Pho"), Path::new("/")), None);
        assert_eq!(
            complete(&typed(".c"), Path::new("/")),
            Some(typed(".cache/"))
        );
        assert_eq!(complete("Mu", &dir), Some("Music/".to_owned()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_path_belongs_to_the_deepest_place() {
        let drive = |mount: &str| heft_scan::Disk {
            name: mount.to_owned(),
            mount: PathBuf::from(mount),
            device: String::new(),
            fs: "ext4".to_owned(),
            total: 1,
            used: 1,
        };
        let (list, here) = places(
            Path::new("/home/sam"),
            "Home",
            vec![drive("/"), drive("/mnt/games")],
        );
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            locate(&list, Path::new("/home/sam/Music")),
            Some((here, names(&["Music"])))
        );
        assert_eq!(
            locate(&list, Path::new("/etc")).map(|l| l.1),
            Some(names(&["etc"]))
        );
        let games = list
            .iter()
            .position(|p| p.path == Path::new("/mnt/games"))
            .unwrap();
        assert_eq!(
            locate(&list, Path::new("/mnt/games")),
            Some((games, vec![]))
        );
    }
}
