//! Made-up home folders for tests, demos and screenshots, so nothing from a
//! real disk ends up in them. The same seed and scale always give the same
//! tree.
//!
//! The tree imitates a casual user's home on a 256–512 GB disk: photos by
//! year and month, a Downloads folder with ISOs in it, a few games, a
//! forgotten virtual machine, and the hidden caches and app data that make
//! up much of a real home folder.

mod rng;

use std::collections::HashSet;

use std::path::PathBuf;

use heft_scan::{Disk, Node};
use rng::{GB, KB, MB, Rng, civil_from_days, days_from_civil};

pub const ROOT: &str = "/home/sam";

/// 2026-12-01 00:00 UTC. Written into the JSON as the scan time so output
/// is identical between runs.
pub const SCANNED_AT: i64 = 1_796_083_200;

/// Generates a home folder. `scale` multiplies the number of entries
/// (and so the total size); 1.0 gives about 15,000 files and 200–300 GB.
pub fn home(seed: u64, scale: f64) -> Node {
    let mut g = Gen {
        rng: Rng::new(seed),
        scale,
    };
    let mut home = Dir::new("sam");
    for area in [
        Gen::documents,
        Gen::downloads,
        Gen::pictures,
        Gen::videos,
        Gen::music,
        Gen::desktop,
        Gen::projects,
        Gen::virtual_machines,
        Gen::cache,
        Gen::local_share,
        Gen::flatpak_data,
        Gen::config,
        Gen::mozilla,
    ] {
        home.dir(area(&mut g));
    }
    for (name, len) in [
        (".bashrc", 3_800),
        (".bash_history", 41_000),
        (".bash_logout", 21),
        (".profile", 807),
        (".gitconfig", 240),
    ] {
        home.file(name, len, g.recent());
    }
    home.build()
}

/// Made-up disks for the picker: the system disk the home folder is on (the
/// home folder plus about 78 GB of system), a large data disk and a USB
/// stick.
pub fn disks(home: &Node) -> Vec<Disk> {
    const GB: u64 = 1_000_000_000;
    let disk = |name: &str, mount: &str, fs: &str, total: u64, used: u64| Disk {
        name: name.into(),
        mount: PathBuf::from(mount),
        device: String::new(),
        fs: fs.into(),
        total,
        used,
    };
    vec![
        disk("System", "/", "ext4", 512 * GB, home.disk + 78 * GB),
        disk("Data", "/mnt/data", "ext4", 2000 * GB, 1124 * GB),
        disk(
            "USB stick",
            "/run/media/sam/USB stick",
            "exfat",
            64 * GB,
            12 * GB,
        ),
    ]
}

struct Gen {
    rng: Rng,
    scale: f64,
}

/// A directory being built. Names are made unique the way a file manager
/// would ("name (2).ext"), since random names can collide.
struct Dir {
    name: String,
    children: Vec<Node>,
    names: HashSet<String>,
}

impl Dir {
    fn new(name: impl Into<String>) -> Dir {
        Dir {
            name: name.into(),
            children: Vec::new(),
            names: HashSet::new(),
        }
    }

    fn unique(&mut self, name: String) -> String {
        if self.names.insert(name.clone()) {
            return name;
        }
        let (stem, ext) = match name.rfind('.') {
            Some(i) if i > 0 => name.split_at(i),
            _ => (name.as_str(), ""),
        };
        (2..)
            .map(|n| format!("{stem} ({n}){ext}"))
            .find(|candidate| self.names.insert(candidate.clone()))
            .unwrap()
    }

    fn file(&mut self, name: impl Into<String>, len: u64, mtime: i64) {
        let name = self.unique(name.into());
        self.children.push(Node::synthetic_file(name, len, mtime));
    }

    fn dir(&mut self, dir: Dir) {
        let mut node = dir.build();
        node.name = self.unique(node.name.to_string_lossy().into_owned()).into();
        self.children.push(node);
    }

    fn build(self) -> Node {
        let mtime = self.children.iter().map(|c| c.mtime).max().unwrap_or(0);
        Node::synthetic_dir(self.name, mtime, self.children)
    }
}

const DAY: i64 = 86_400;

fn date(y: i64, m: i64, d: i64) -> i64 {
    days_from_civil(y, m, d) * DAY
}

fn ymd(t: i64) -> (i64, i64, i64) {
    civil_from_days(t.div_euclid(DAY))
}

const GAMES: &[&str] = &[
    "Hollow Lantern",
    "Starfall Tactics",
    "Ironvale",
    "Driftwood Isles",
    "Neon Courier",
    "The Long Orbit",
    "Moss & Mortar",
    "Cinder Peaks",
];

const ARTISTS: &[&str] = &[
    "Glass Harbor",
    "Mira Okonkwo",
    "The Paper Kites Club",
    "Juniper Vale",
    "Lowland Static",
    "Saffron Days",
    "Otto Brandt Trio",
    "Northern Fen",
    "Kaito Mori",
    "Velvet Assembly",
    "Lucía Ferrer",
    "Quiet Radio",
    "Ash & Amber",
    "Fjordlight",
    "Dune Theory",
];

const WORDS: &[&str] = &[
    "Budget",
    "Report",
    "Proposal",
    "Meeting notes",
    "Invoice",
    "Plan",
    "Summary",
    "Presentation",
    "Draft",
    "Contract",
    "Schedule",
    "Overview",
    "Feedback",
    "Checklist",
];

const NPM_PACKAGES: &[&str] = &[
    "react",
    "react-dom",
    "typescript",
    "vite",
    "esbuild",
    "rollup",
    "postcss",
    "autoprefixer",
    "tailwindcss",
    "lodash",
    "date-fns",
    "zod",
    "eslint",
    "prettier",
    "@babel/core",
    "@babel/parser",
    "@types/node",
    "@types/react",
    "chalk",
    "commander",
    "semver",
    "glob",
    "minimatch",
    "picocolors",
    "nanoid",
    "browserslist",
    "caniuse-lite",
    "source-map",
    "acorn",
    "debug",
    "ms",
    "yaml",
    "fast-glob",
    "micromatch",
    "braces",
    "rxjs",
    "tslib",
    "core-js",
    "regenerator-runtime",
    "sharp",
];

const PY_PACKAGES: &[&str] = &[
    "numpy",
    "pandas",
    "scipy",
    "matplotlib",
    "seaborn",
    "statsmodels",
    "pip",
    "setuptools",
    "jupyterlab",
    "ipykernel",
    "requests",
    "pyarrow",
    "sklearn",
    "PIL",
];

impl Gen {
    fn count(&mut self, base: f64) -> u64 {
        let jitter = 0.75 + 0.5 * self.rng.unit();
        ((base * self.scale * jitter).round() as u64).max(1)
    }

    /// A time between `from` and `to` (Unix seconds).
    fn between(&mut self, from: i64, to: i64) -> i64 {
        from + self.rng.range(0, (to - from) as u64) as i64
    }

    /// Within the last year.
    fn recent(&mut self) -> i64 {
        self.between(SCANNED_AT - 365 * DAY, SCANNED_AT)
    }

    /// Within the last six years.
    fn any_time(&mut self) -> i64 {
        self.between(date(2020, 9, 1), SCANNED_AT)
    }

    fn documents(&mut self) -> Dir {
        let mut docs = Dir::new("Documents");

        let mut uni = Dir::new("Uni");
        for (course, year) in [
            ("Statistics I", 2021),
            ("Statistics II", 2022),
            ("Interaction Design", 2022),
            ("Cognitive Psychology", 2021),
            ("Databases", 2023),
            ("Research Methods", 2023),
            ("Ethics in Technology", 2024),
            ("Visual Communication", 2024),
        ] {
            let mut dir = Dir::new(course);
            let start = date(year, 10, 1);
            for n in 1..=self.count(12.0) {
                let t = start + n as i64 * 7 * DAY;
                let len = self.rng.size(2.5 * MB, 0.8);
                dir.file(format!("Lecture {n:02}.pdf"), len, t);
            }
            for n in 1..=self.rng.range(2, 5) {
                let len = self.rng.size(400.0 * KB, 0.9);
                let t = start + self.rng.range(20, 120) as i64 * DAY;
                dir.file(format!("Assignment {n}.docx"), len, t);
            }
            let len = self.rng.size(150.0 * KB, 0.7);
            dir.file("Notes.odt", len, start + 100 * DAY);
            uni.dir(dir);
        }
        docs.dir(uni);

        let mut thesis = Dir::new("Thesis");
        let mut figures = Dir::new("figures");
        for n in 1..=self.count(30.0) {
            let len = self.rng.size(300.0 * KB, 1.0);
            let t = self.between(date(2025, 3, 1), date(2025, 9, 30));
            figures.file(format!("figure-{n:02}.png"), len, t);
        }
        thesis.dir(figures);
        for v in 1..=self.rng.range(6, 14) {
            let t = date(2025, 3, 1) + v as i64 * 12 * DAY;
            thesis.file(
                format!("thesis-draft-v{v}.docx"),
                self.rng.size(1.2 * MB, 0.3),
                t,
            );
        }
        thesis.file(
            "thesis-final.pdf",
            self.rng.size(8.0 * MB, 0.2),
            date(2025, 9, 28),
        );
        docs.dir(thesis);

        let mut work = Dir::new("Work");
        for _ in 0..self.count(45.0) {
            let word = self.rng.pick(WORDS);
            let (ext, median) = *self.rng.pick(&[
                ("docx", 250.0 * KB),
                ("xlsx", 120.0 * KB),
                ("pdf", 900.0 * KB),
                ("pptx", 6.0 * MB),
            ]);
            let t = self.recent();
            let (y, m, _) = ymd(t);
            let len = self.rng.size(median, 0.9);
            work.file(format!("{word} {y}-{m:02}.{ext}"), len, t);
        }
        docs.dir(work);

        let mut taxes = Dir::new("Taxes");
        for year in 2021..=2025 {
            let mut dir = Dir::new(year.to_string());
            for _ in 0..self.rng.range(3, 9) {
                let n = self.rng.range(1000, 9999);
                let len = self.rng.size(180.0 * KB, 0.6);
                dir.file(format!("scan_{n}.pdf"), len, date(year + 1, 4, 10));
            }
            taxes.dir(dir);
        }
        docs.dir(taxes);

        for _ in 0..self.count(12.0) {
            let word = self.rng.pick(WORDS);
            let t = self.any_time();
            docs.file(format!("{word}.pdf"), self.rng.size(500.0 * KB, 1.0), t);
        }
        docs
    }

    fn downloads(&mut self) -> Dir {
        let mut dl = Dir::new("Downloads");
        for (name, len) in [
            ("ubuntu-24.04.1-desktop-amd64.iso", 6_114_656_256),
            ("Fedora-Workstation-Live-x86_64-41-1.4.iso", 2_398_404_608),
            ("archlinux-2025.06.01-x86_64.iso", 1_234_829_312),
            ("Lecture recording 2024-11-12.mp4", 4_212_883_456),
        ] {
            let t = self.any_time();
            dl.file(name, len, t);
        }
        for _ in 0..self.count(25.0) {
            let t = self.any_time();
            let (y, m, d) = ymd(t);
            let n = self.rng.range(100, 999);
            match self.rng.range(0, 6) {
                0 => dl.file(
                    format!("invoice_{y}_{m:02}_{n}.pdf"),
                    self.rng.size(90.0 * KB, 0.5),
                    t,
                ),
                1 => dl.file(
                    format!("IMG-{y}{m:02}{d:02}-WA{n:04}.jpg"),
                    self.rng.size(250.0 * KB, 0.6),
                    t,
                ),
                2 => dl.file(
                    format!("archive ({n}).zip"),
                    self.rng.size(40.0 * MB, 1.6),
                    t,
                ),
                3 => dl.file(
                    format!("setup-{n}.AppImage"),
                    self.rng.size(140.0 * MB, 0.5),
                    t,
                ),
                4 => dl.file(
                    format!("{}.pdf", self.rng.pick(WORDS)),
                    self.rng.size(700.0 * KB, 1.0),
                    t,
                ),
                5 => dl.file(format!("song-{n}.mp3"), self.rng.size(7.0 * MB, 0.3), t),
                _ => dl.file(format!("dataset-{n}.csv"), self.rng.size(25.0 * MB, 1.5), t),
            }
        }
        dl
    }

    fn pictures(&mut self) -> Dir {
        let mut pics = Dir::new("Pictures");
        let mut camera = Dir::new("Camera");
        for year in 2017..=2026 {
            let mut year_dir = Dir::new(year.to_string());
            for month in 1..=12 {
                if date(year, month, 1) > SCANNED_AT || self.rng.chance(0.35) {
                    continue;
                }
                let mut month_dir = Dir::new(format!("{year}-{month:02}"));
                let from = date(year, month, 1);
                let to = (from + 28 * DAY).min(SCANNED_AT);
                for _ in 0..self.count(22.0) {
                    let t = self.between(from, to);
                    let (y, m, d) = ymd(t);
                    let s = t.rem_euclid(DAY);
                    let stamp = format!(
                        "{y}{m:02}{d:02}_{:02}{:02}{:02}",
                        s / 3600,
                        s / 60 % 60,
                        s % 60
                    );
                    if self.rng.chance(0.06) {
                        let len = self.rng.size(120.0 * MB, 0.9);
                        month_dir.file(format!("VID_{stamp}.mp4"), len, t);
                    } else {
                        let len = self.rng.size(4.2 * MB, 0.35);
                        month_dir.file(format!("IMG_{stamp}.jpg"), len, t);
                    }
                }
                year_dir.dir(month_dir);
            }
            camera.dir(year_dir);
        }
        pics.dir(camera);

        let mut shots = Dir::new("Screenshots");
        for _ in 0..self.count(160.0) {
            let t = self.any_time();
            let (y, m, d) = ymd(t);
            let s = t.rem_euclid(DAY);
            let name = format!(
                "Screenshot from {y}-{m:02}-{d:02} {:02}-{:02}-{:02}.png",
                s / 3600,
                s / 60 % 60,
                s % 60
            );
            shots.file(name, self.rng.size(600.0 * KB, 0.8), t);
        }
        pics.dir(shots);

        let mut walls = Dir::new("Wallpapers");
        for n in 1..=self.count(14.0) {
            let t = self.any_time();
            walls.file(
                format!("wallpaper-{n}.jpg"),
                self.rng.size(3.0 * MB, 0.5),
                t,
            );
        }
        pics.dir(walls);
        pics
    }

    fn videos(&mut self) -> Dir {
        let mut videos = Dir::new("Videos");
        for _ in 0..self.count(14.0) {
            let t = self.any_time();
            let (y, m, d) = ymd(t);
            let ext = if self.rng.chance(0.5) { "mp4" } else { "mkv" };
            let name = format!("{} {y}-{m:02}-{d:02}.{ext}", self.rng.pick(WORDS));
            videos.file(name, self.rng.size(900.0 * MB, 0.8), t);
        }
        let mut obs = Dir::new("Screen recordings");
        for _ in 0..self.count(6.0) {
            let t = self.recent();
            let (y, m, d) = ymd(t);
            let s = t.rem_euclid(DAY);
            let name = format!(
                "{y}-{m:02}-{d:02} {:02}-{:02}-{:02}.mkv",
                s / 3600,
                s / 60 % 60,
                s % 60
            );
            obs.file(name, self.rng.size(3.5 * GB, 0.6), t);
        }
        videos.dir(obs);
        videos
    }

    fn music(&mut self) -> Dir {
        let mut music = Dir::new("Music");
        let artists = (self.count(15.0) as usize).min(ARTISTS.len());
        for artist in &ARTISTS[..artists] {
            let mut artist_dir = Dir::new(*artist);
            let lossless = self.rng.chance(0.4);
            for album in 1..=self.rng.range(1, 3) {
                let mut album_dir = Dir::new(format!("Album {album}"));
                let t = self.any_time();
                for track in 1..=self.rng.range(8, 14) {
                    let (ext, len) = if lossless {
                        ("flac", self.rng.size(32.0 * MB, 0.3))
                    } else {
                        ("mp3", self.rng.size(8.0 * MB, 0.3))
                    };
                    album_dir.file(format!("{track:02} Track {track}.{ext}"), len, t);
                }
                album_dir.file("cover.jpg", self.rng.size(400.0 * KB, 0.5), t);
                artist_dir.dir(album_dir);
            }
            music.dir(artist_dir);
        }
        music
    }

    fn desktop(&mut self) -> Dir {
        let mut desk = Dir::new("Desktop");
        for _ in 0..self.count(5.0) {
            let t = self.recent();
            let name = format!("{}.pdf", self.rng.pick(WORDS));
            desk.file(name, self.rng.size(800.0 * KB, 1.0), t);
        }
        desk.file("todo.txt", 1_240, self.recent());
        desk
    }

    fn projects(&mut self) -> Dir {
        let mut projects = Dir::new("Projects");

        let mut site = Dir::new("portfolio-site");
        let mut src = Dir::new("src");
        for n in 0..self.count(40.0) {
            let ext = self.rng.pick(&["tsx", "ts", "css"]);
            let t = self.recent();
            src.file(format!("module{n}.{ext}"), self.rng.size(3.0 * KB, 0.8), t);
        }
        site.dir(src);
        let node_modules = self.node_modules(2);
        site.dir(node_modules);
        let git = self.git();
        site.dir(git);
        for (name, len) in [
            ("package.json", 1_400),
            ("package-lock.json", 310_000),
            ("README.md", 2_100),
        ] {
            site.file(name, len, self.recent());
        }
        projects.dir(site);

        let mut analysis = Dir::new("thesis-analysis");
        let mut venv = Dir::new(".venv");
        let mut lib = Dir::new("lib");
        let mut py = Dir::new("python3.12");
        let mut site_packages = Dir::new("site-packages");
        for package in PY_PACKAGES {
            let mut dir = Dir::new(*package);
            let t = date(2025, 2, 14);
            for n in 0..self.count(60.0) {
                dir.file(format!("module_{n}.py"), self.rng.size(9.0 * KB, 1.0), t);
            }
            for n in 0..self.rng.range(0, 4) {
                let len = self.rng.size(8.0 * MB, 1.0);
                dir.file(format!("_core{n}.cpython-312-x86_64-linux-gnu.so"), len, t);
            }
            site_packages.dir(dir);
        }
        py.dir(site_packages);
        lib.dir(py);
        venv.dir(lib);
        analysis.dir(venv);
        let mut data = Dir::new("data");
        for name in ["survey-raw.csv", "survey-clean.csv", "eye-tracking.parquet"] {
            let t = self.between(date(2025, 3, 1), date(2025, 8, 1));
            data.file(name, self.rng.size(600.0 * MB, 0.8), t);
        }
        analysis.dir(data);
        for n in 1..=self.rng.range(4, 9) {
            let t = self.between(date(2025, 3, 1), date(2025, 9, 1));
            analysis.file(
                format!("analysis-{n}.ipynb"),
                self.rng.size(900.0 * KB, 1.2),
                t,
            );
        }
        projects.dir(analysis);

        let mut game = Dir::new("game-jam-2024");
        let mut assets = Dir::new("assets");
        for n in 0..self.count(120.0) {
            let (ext, median) = *self.rng.pick(&[("png", 40.0 * KB), ("wav", 900.0 * KB)]);
            let t = date(2024, 4, 20);
            assets.file(format!("asset_{n}.{ext}"), self.rng.size(median, 1.0), t);
        }
        game.dir(assets);
        let mut imported = Dir::new(".godot");
        for _ in 0..self.count(240.0) {
            let name = format!("{}.ctex", self.rng.hex(32));
            imported.file(name, self.rng.size(60.0 * KB, 1.0), date(2024, 4, 21));
        }
        game.dir(imported);
        game.file("project.godot", 2_300, date(2024, 4, 21));
        projects.dir(game);

        projects
    }

    fn node_modules(&mut self, depth: u32) -> Dir {
        let mut dir = Dir::new("node_modules");
        let t = self.recent();
        let packages = if depth == 2 {
            NPM_PACKAGES.len()
        } else {
            self.rng.range(1, 4) as usize
        };
        for _ in 0..packages {
            let name = *self.rng.pick(NPM_PACKAGES);
            let mut package = match name.split_once('/') {
                Some((scope, _)) => Dir::new(scope),
                None => Dir::new(name),
            };
            let mut dist = Dir::new("dist");
            for n in 0..self.count(25.0) {
                let len = self.rng.size(6.0 * KB, 1.4);
                dist.file(format!("chunk-{n}.js"), len, t);
                if self.rng.chance(0.5) {
                    let len = self.rng.size(12.0 * KB, 1.4);
                    dist.file(format!("chunk-{n}.js.map"), len, t);
                }
            }
            package.dir(dist);
            if name == "sharp" {
                let len = self.rng.size(18.0 * MB, 0.2);
                package.file("libvips-cpp.so", len, t);
            }
            for (file, len) in [
                ("package.json", 1_800),
                ("README.md", 6_000),
                ("LICENSE", 1_100),
            ] {
                package.file(file, len, t);
            }
            if depth > 1 && self.rng.chance(0.2) {
                let nested = self.node_modules(depth - 1);
                package.dir(nested);
            }
            dir.dir(package);
        }
        dir
    }

    fn git(&mut self) -> Dir {
        let mut git = Dir::new(".git");
        let mut objects = Dir::new("objects");
        for _ in 0..self.count(60.0) {
            let mut fan = Dir::new(self.rng.hex(2));
            for _ in 0..self.rng.range(1, 8) {
                let t = self.recent();
                fan.file(self.rng.hex(38), self.rng.size(1.5 * KB, 1.0), t);
            }
            objects.dir(fan);
        }
        let mut pack = Dir::new("pack");
        let id = self.rng.hex(40);
        let t = self.recent();
        pack.file(format!("pack-{id}.pack"), self.rng.size(80.0 * MB, 0.8), t);
        pack.file(format!("pack-{id}.idx"), self.rng.size(1.0 * MB, 0.5), t);
        objects.dir(pack);
        git.dir(objects);
        for (name, len) in [("HEAD", 21), ("config", 300), ("index", 48_000)] {
            git.file(name, len, t);
        }
        git
    }

    fn virtual_machines(&mut self) -> Dir {
        // The one huge file that's easy to forget.
        let mut vms = Dir::new("VirtualBox VMs");
        let mut win = Dir::new("Windows 11");
        let t = date(2023, 5, 9);
        win.file("Windows 11.vdi", self.rng.size(41.0 * GB, 0.08), t);
        win.file("Windows 11.vbox", 9_800, t);
        let mut logs = Dir::new("Logs");
        for n in 0..4 {
            logs.file(format!("VBox.log.{n}"), self.rng.size(200.0 * KB, 0.5), t);
        }
        win.dir(logs);
        vms.dir(win);
        vms
    }

    fn cache(&mut self) -> Dir {
        let mut cache = Dir::new(".cache");

        let mut firefox = Dir::new("mozilla");
        let mut profile = Dir::new("firefox");
        let mut default = Dir::new(format!("{}.default-release", self.rng.hex(8)));
        let mut cache2 = Dir::new("cache2");
        let mut entries = Dir::new("entries");
        for _ in 0..self.count(2500.0) {
            let name = self.rng.hex(40).to_uppercase();
            let t = self.recent();
            entries.file(name, self.rng.size(25.0 * KB, 1.6), t);
        }
        cache2.dir(entries);
        default.dir(cache2);
        profile.dir(default);
        firefox.dir(profile);
        cache.dir(firefox);

        let mut thumbnails = Dir::new("thumbnails");
        for (size, median, base) in [("normal", 25.0 * KB, 1200.0), ("large", 90.0 * KB, 900.0)] {
            let mut dir = Dir::new(size);
            for _ in 0..self.count(base) {
                let t = self.any_time();
                dir.file(
                    format!("{}.png", self.rng.hex(32)),
                    self.rng.size(median, 0.5),
                    t,
                );
            }
            thumbnails.dir(dir);
        }
        cache.dir(thumbnails);

        let mut pip = Dir::new("pip");
        let mut http = Dir::new("http-v2");
        for _ in 0..self.count(40.0) {
            let mut fan = Dir::new(self.rng.hex(1));
            for _ in 0..self.rng.range(1, 6) {
                let t = date(2025, 2, 14);
                fan.file(self.rng.hex(56), self.rng.size(2.0 * MB, 1.8), t);
            }
            http.dir(fan);
        }
        pip.dir(http);
        cache.dir(pip);

        let mut fonts = Dir::new("fontconfig");
        for _ in 0..self.count(30.0) {
            let t = self.recent();
            let name = format!("{}-le64.cache-9", self.rng.hex(32));
            fonts.file(name, self.rng.size(30.0 * KB, 1.0), t);
        }
        cache.dir(fonts);
        cache
    }

    fn local_share(&mut self) -> Dir {
        let mut local = Dir::new(".local");
        let mut share = Dir::new("share");

        let mut steam = Dir::new("Steam");
        let mut steamapps = Dir::new("steamapps");
        let mut common = Dir::new("common");
        let mut compat = Dir::new("compatdata");
        let mut shaders = Dir::new("shadercache");
        let games = (self.count(5.0) as usize).clamp(1, GAMES.len());
        for game in &GAMES[..games] {
            let installed = self.recent();
            let id = self.rng.range(200_000, 2_900_000);
            let mut dir = Dir::new(*game);
            let mut data = Dir::new("Data");
            for n in 0..self.rng.range(2, 9) {
                let len = self.rng.size(2.5 * GB, 0.7);
                data.file(format!("content{n}.pak"), len, installed);
            }
            for n in 0..self.count(120.0) {
                let len = self.rng.size(200.0 * KB, 1.5);
                data.file(format!("asset{n}.bin"), len, installed);
            }
            dir.dir(data);
            dir.file(
                format!("{}.exe", game.replace(' ', "")),
                self.rng.size(90.0 * MB, 0.5),
                installed,
            );
            common.dir(dir);

            let mut prefix = Dir::new(id.to_string());
            let mut pfx = Dir::new("pfx");
            let mut drive_c = Dir::new("drive_c");
            let mut windows = Dir::new("windows");
            let mut system32 = Dir::new("system32");
            for n in 0..self.count(260.0) {
                let len = self.rng.size(300.0 * KB, 1.2);
                system32.file(format!("lib{n}.dll"), len, installed);
            }
            windows.dir(system32);
            drive_c.dir(windows);
            pfx.dir(drive_c);
            prefix.dir(pfx);
            compat.dir(prefix);

            let mut shader = Dir::new(id.to_string());
            let len = self.rng.size(350.0 * MB, 0.8);
            shader.file("fozpipelinesv6.foz", len, self.recent());
            shaders.dir(shader);
        }
        steamapps.dir(common);
        steamapps.dir(compat);
        steamapps.dir(shaders);
        steam.dir(steamapps);
        share.dir(steam);

        let mut trash = Dir::new("Trash");
        let mut files = Dir::new("files");
        let mut info = Dir::new("info");
        for _ in 0..self.count(25.0) {
            let t = self.recent();
            let (name, len) = match self.rng.range(0, 3) {
                0 => (
                    format!("{}.pdf", self.rng.pick(WORDS)),
                    self.rng.size(1.0 * MB, 1.0),
                ),
                1 => (
                    format!("old-backup-{}.zip", self.rng.range(1, 99)),
                    self.rng.size(900.0 * MB, 0.8),
                ),
                2 => (
                    format!("IMG_{}.jpg", self.rng.range(1000, 9999)),
                    self.rng.size(4.0 * MB, 0.3),
                ),
                _ => (
                    format!("movie-{}.mkv", self.rng.range(1, 99)),
                    self.rng.size(1.8 * GB, 0.4),
                ),
            };
            let name = files.unique(name);
            files
                .children
                .push(Node::synthetic_file(name.clone(), len, t));
            info.file(format!("{name}.trashinfo"), 90, t);
        }
        trash.dir(files);
        trash.dir(info);
        share.dir(trash);

        let mut fonts = Dir::new("fonts");
        for n in 0..self.count(12.0) {
            let t = self.any_time();
            fonts.file(
                format!("Font{n}-Regular.ttf"),
                self.rng.size(300.0 * KB, 0.8),
                t,
            );
        }
        share.dir(fonts);
        share.file("recently-used.xbel", 184_000, self.recent());

        local.dir(share);
        local
    }

    fn flatpak_data(&mut self) -> Dir {
        let mut var = Dir::new(".var");
        let mut app = Dir::new("app");
        for (id, median) in [
            ("com.spotify.Client", 1.8 * GB),
            ("com.discordapp.Discord", 600.0 * MB),
            ("org.gimp.GIMP", 120.0 * MB),
            ("org.libreoffice.LibreOffice", 60.0 * MB),
        ] {
            let mut dir = Dir::new(id);
            let mut cache = Dir::new("cache");
            let files = self.count(80.0);
            for _ in 0..files {
                let t = self.recent();
                let len = self.rng.size(median / files as f64, 1.2);
                cache.file(self.rng.hex(16), len, t);
            }
            dir.dir(cache);
            let mut config = Dir::new("config");
            for n in 0..self.rng.range(2, 10) {
                let t = self.recent();
                config.file(format!("settings{n}.json"), self.rng.size(2.0 * KB, 1.0), t);
            }
            dir.dir(config);
            app.dir(dir);
        }
        var.dir(app);
        var
    }

    fn config(&mut self) -> Dir {
        let mut config = Dir::new(".config");
        for app in [
            "Code",
            "libreoffice",
            "gtk-4.0",
            "pulse",
            "VirtualBox",
            "obs-studio",
            "dconf",
            "autostart",
            "fontconfig",
            "mimeapps",
        ] {
            let mut dir = Dir::new(app);
            for n in 0..self.count(25.0) {
                let t = self.any_time();
                dir.file(format!("settings{n}.conf"), self.rng.size(3.0 * KB, 1.4), t);
            }
            config.dir(dir);
        }
        config
    }

    fn mozilla(&mut self) -> Dir {
        let mut mozilla = Dir::new(".mozilla");
        let mut firefox = Dir::new("firefox");
        let mut profile = Dir::new(format!("{}.default-release", self.rng.hex(8)));
        let t = self.recent();
        for (name, median) in [
            ("places.sqlite", 40.0 * MB),
            ("favicons.sqlite", 12.0 * MB),
            ("cookies.sqlite", 2.0 * MB),
        ] {
            profile.file(name, self.rng.size(median, 0.3), t);
        }
        let mut storage = Dir::new("storage");
        for _ in 0..self.count(90.0) {
            let host = format!("https+++{}.example", self.rng.hex(6));
            let mut site = Dir::new(host);
            for n in 0..self.rng.range(1, 8) {
                site.file(format!("{n}.sqlite"), self.rng.size(200.0 * KB, 1.5), t);
            }
            storage.dir(site);
        }
        profile.dir(storage);
        firefox.dir(profile);
        mozilla.dir(firefox);
        mozilla
    }
}

#[cfg(test)]
mod tests;
