# Architecture

How heft is put together, for anyone reading or changing the code. The
user-facing guide is at <https://lead0lead.github.io/heft/>.

## The crates

```
crates/
├── heft-scan      walks a folder tree; the heft-scan command
├── heft-geom      the hyperbolic geometry and the map layout; no UI
├── heft           the eframe/egui app: window, input, drawing
└── heft-fixture   a made-up home folder for tests and screenshots
macos/             heft for Mac, an app of its own around the first two
```

This file is about the Linux app and what both share;
[macos/README.md](macos/README.md) is about the Mac one.

The design (the map, its geometry, the interaction and the colors) was
worked out first in a browser prototype, which isn't part of this
repository; the native app follows it.

- **heft-scan** scans folders in parallel (rayon), records disk
  usage (`st_blocks`) and apparent size, counts hard links once, and
  stays on one filesystem. `scan_live` hands out snapshots while it
  runs. It also lists the disks and reads and writes scans as JSON.
- **heft-geom** turns a scan into a `Map`: a flat list of entries in
  breadth-first order, so each folder's children are a contiguous run,
  each with its cell in polar coordinates around the root. It also has
  the camera maths: projecting into the Poincaré disk, dragging, gliding,
  and finding what's visible, and it decides where names go. Most of heft's tests are here.
- **heft** is the window. `app.rs` holds the state and the frame loop;
  `scene.rs` works out the visible cells and labels; `gpu.rs` draws them
  with vello; `picker.rs` is the disk picker; `info.rs` the panel;
  `desktop.rs` talks to the rest of the desktop; `theme.rs` and
  `style.rs` are colors, fonts and egui's look.

## The map

The layout is a sunburst in hyperbolic polar coordinates. Each cell takes
its share of its parent's angle, and reaches out until it's
`cell_width` wide (θ·sinh ρ = w), within a minimum and maximum depth, so
small folders get deep cells and large ones shallow rings. Because the
circumference grows as sinh ρ, there is room for every level.

The camera is a point in that plane. Drawing projects every cell edge
into the Poincaré disk as seen from the camera, with "north" kept up, so
the view never rolls. Edges are subdivided until they're within a third
of a pixel of the true curve. Cells are skipped by their exact hyperbolic
distance from the camera, and whole subtrees once they're too far or too
thin, which keeps a frame to a few milliseconds for a million files.

## Threads

```
  UI thread (egui frames)
    ◀── scans: snapshots while scanning, then the map
    ◀── edits: rescans, trash, undo, each as a rebuilt map
    ◀── desktop actions that failed (open, terminal, ...)
    ◀── theme.toml and the desktop's light/dark and accent, polled
    ◀── changes on disk in the folders on screen (inotify)
    ◀── preview images, decoded off the UI thread
```

Maps are shared as `Arc<Map>`, so the window keeps drawing one while a
change to it is worked out on another thread; the new map replaces it in
one step, and the old one is freed on another thread, since a big one
takes over 100 ms to free.

## The desktop

heft uses no toolkit beyond egui, and reaches the desktop through
standard tools: `xdg-open`, the portal's OpenURI and Settings interfaces
over `busctl`, `FileManager1` over `dbus-send`, `gio trash` for the
freedesktop trash, `fc-match` for fonts, and the freedesktop thumbnail
cache for previews.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the same on every push. A tag `vX.Y.Z` builds the release archive
(`.github/workflows/release.yml`).
