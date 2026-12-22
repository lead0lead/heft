# Changelog

All notable changes to heft. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and heft uses
[semantic versioning](https://semver.org/).

## [Unreleased]

## [0.2.1] — 2026-12-22

### Fixed

- Names on the map stay inside their cells, and move along to where they
  fit instead of being cut short.
- Text is light or dark by which reads better on its color.
- The crosshair fades out where there's text in the middle of the map.
- In the disk picker, text sits in the middle of its ring, and a ring no
  longer overflows on btrfs and XFS when files share their space.

### macOS

- heft no longer keeps you waiting on a Mac that has just started. Its
  window could take minutes to appear there.
- Text on the map is light where dark was only just as readable.

## [0.2.0] — 2026-12-22

The first release for the Mac. Nothing changes on Linux.

### macOS

- heft for Mac: a native app with the same map, trackpad gestures, Quick
  Look, an inspector, and updates that install themselves. It needs macOS
  14 or later.

## [0.1.0] — 2026-12-21

The first release.

### Added

- A map of a folder's disk use in the hyperbolic plane: the folder on
  screen sits large in the middle, with its parents and siblings around
  it, getting smaller toward the rim. Each cell's angle is its share of
  the space; its color is the kind of file that fills it.
- Moving around by dragging, throwing, two-finger scrolling, clicking a
  folder to glide there, pinching (or Ctrl+wheel, `+` and `-`) one level
  in or out, and keys for up, back and home.
- The map grows while the scan runs.
- A panel with what's under the crosshair: size, share, file count, the
  kinds of files in it, a preview for images, and its actions.
- Open, open with, show in folder, terminal here, copy path, rescan, and
  move to the trash with a confirmation and undo.
- A disk picker with the home folder and each disk, with their used and
  free space.
- An editable path bar (Ctrl+L) with Tab completion.
- A note in the panel when a folder on screen changed on disk since the
  scan.
- Light and dark themes that follow the desktop, its accent color, and
  `~/.config/heft/theme.toml` for your own colors or a base16 scheme,
  reloaded as you edit it.
- `heft-scan`, which writes a scan as JSON, and `heft scan.json` to look
  at it on another machine.
- A first-run hint and a `?` list of gestures and keys.
- Arrow keys: Up and Down between a folder and its largest child, Left
  and Right round the folders of the same parent, or between disks.
- Less motion when the desktop has animations turned off.
