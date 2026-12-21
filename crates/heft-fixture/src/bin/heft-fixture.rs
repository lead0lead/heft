use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use heft_fixture::{ROOT, SCANNED_AT, disks, home};
use heft_scan::write_json;

const USAGE: &str = "\
usage: heft-fixture [options]

Writes a made-up home folder as JSON, in the same format as heft-scan.

options:
  --seed N      which tree to make (default 1)
  --scale X     multiply the number of entries by X (default 1.0)
  -o FILE       write to FILE instead of standard output
  -h, --help    show this help";

fn main() -> ExitCode {
    let mut seed = 1;
    let mut scale = 1.0;
    let mut output = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        let parsed = match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--seed" => value("--seed").and_then(|v| {
                v.parse()
                    .map(|n| seed = n)
                    .map_err(|_| format!("bad seed {v}"))
            }),
            "--scale" => value("--scale").and_then(|v| match v.parse::<f64>() {
                Ok(x) if x > 0.0 => {
                    scale = x;
                    Ok(())
                }
                _ => Err(format!("bad scale {v}")),
            }),
            "-o" => value("-o").map(|v| output = Some(PathBuf::from(v))),
            other => Err(format!("unknown argument {other}")),
        };
        if let Err(message) = parsed {
            eprintln!("heft-fixture: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    }

    let tree = home(seed, scale);
    let disks = disks(&tree);
    let root = Path::new(ROOT);
    let written = match &output {
        Some(file) => File::create(file).and_then(|f| {
            let mut out = BufWriter::new(f);
            write_json(&mut out, root, SCANNED_AT, &tree, &disks)?;
            out.flush()
        }),
        None => {
            let mut out = BufWriter::new(io::stdout().lock());
            write_json(&mut out, root, SCANNED_AT, &tree, &disks).and_then(|()| out.flush())
        }
    };
    if let Err(err) = written {
        eprintln!("heft-fixture: writing output: {err}");
        return ExitCode::FAILURE;
    }
    eprintln!(
        "seed {seed}, scale {scale}: {} bytes on disk, {} files, {} directories",
        tree.disk,
        tree.files,
        tree.dirs()
    );
    ExitCode::SUCCESS
}
