use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use heft_scan::{Options, list_disks, scan, write_json};

const USAGE: &str = "\
usage: heft-scan [options] PATH

Scans PATH and writes its size tree as JSON.

options:
  -o FILE            write to FILE instead of standard output
  --cross-mounts     also scan directories on other filesystems
  -h, --help         show this help";

fn main() -> ExitCode {
    let mut path = None;
    let mut output = None;
    let mut options = Options::default();

    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            Some("-o") => match args.next() {
                Some(file) => output = Some(PathBuf::from(file)),
                None => return usage_error("-o needs a file name"),
            },
            Some("--cross-mounts") => options.one_file_system = false,
            Some(flag) if flag.starts_with('-') => {
                return usage_error(&format!("unknown option {flag}"));
            }
            _ if path.is_none() => path = Some(PathBuf::from(arg)),
            _ => return usage_error("only one PATH can be scanned"),
        }
    }
    let Some(path) = path else {
        return usage_error("missing PATH");
    };

    let start = Instant::now();
    let tree = match scan(&path, options) {
        Ok(tree) => tree,
        Err(err) => {
            eprintln!("heft-scan: {}: {err}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let elapsed = start.elapsed();

    let root = path.canonicalize().unwrap_or(path);
    let scanned_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let disks = list_disks();
    let written = match &output {
        Some(file) => File::create(file).and_then(|f| {
            let mut out = BufWriter::new(f);
            write_json(&mut out, &root, scanned_at, &tree, &disks)?;
            out.flush()
        }),
        None => {
            let mut out = BufWriter::new(io::stdout().lock());
            write_json(&mut out, &root, scanned_at, &tree, &disks).and_then(|()| out.flush())
        }
    };
    if let Err(err) = written {
        eprintln!("heft-scan: writing output: {err}");
        return ExitCode::FAILURE;
    }

    eprintln!(
        "{}: {} bytes on disk ({} apparent), {} files, {} directories, {} unreadable, {:.2} s",
        root.display(),
        tree.disk,
        tree.apparent,
        tree.files,
        tree.dirs(),
        tree.unreadable_dirs(),
        elapsed.as_secs_f64(),
    );
    ExitCode::SUCCESS
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("heft-scan: {message}\n\n{USAGE}");
    ExitCode::from(2)
}
