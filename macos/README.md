# heft for Mac

A native Mac app around the same scanner and the same map as heft for
Linux. The two share `crates/heft-scan` and `crates/heft-geom`; all else
that's for the Mac is in this folder, and none of it is built on Linux.

- `core/` is everything that isn't AppKit, in Rust: the places, the
  camera, scans, and the triangles of each frame. It has a C interface
  (`Sources/HeftCore/heft_core.h`) and is tested on Linux as well.
- `Sources/Heft/` is the app, in Swift. `MapView` takes the trackpad and
  the keys, `Renderer` draws with Metal, `MainWindow` is the window and
  its commands.
- `build.sh` makes the app, `make-keys.sh` the keys for releases, and
  `appcast.py` the feed it checks for updates.
- `test-update.sh` and `test-app.sh` run what `build.sh --release` made:
  an update from an older version, and the app itself, by its keys. They
  take over the screen, so they're meant for CI.

## Build

With Xcode 16 or newer and a [Rust toolchain](https://rustup.rs):

```sh
macos/build.sh
open macos/build/heft.app
```

An app you built yourself doesn't look for updates.

## Release

Releases for Linux and Mac share a version and a tag. Run
`macos/make-keys.sh` once before the first one. After that a tag `vX.Y.Z`
builds the disk image, signs it, and adds it to the release with the feed
(`.github/workflows/macos.yml`). Notes under a `### macOS` heading in
`CHANGELOG.md` are what heft shows when it offers the update.
