# heft

See what takes up space on your disks, as a map you can move around. For
Linux and macOS.

![heft gliding from a home folder into Pictures, throwing the map over to Camera, then stepping out to the disk picker and back into the home folder](docs/src/demo.gif)
<sub>heft on Linux. The home folder and disks in the recording are made up.</sub>

heft draws your folders in the hyperbolic plane. The folder you're
looking at sits large in the middle, and everything around it, its
parents and siblings too, stays on the map, getting smaller toward the
rim. Each cell's angle is its share of the space, and its color is the
kind of file that fills it.

- **A map, not a list.** Drag it, throw it, click a folder to glide
  there, pinch to step in and out. You always see where you are.
- **Fast.** Folders are scanned in parallel, the map fills in while the
  scan runs, and moving around stays smooth with a million files on it.
- **Make room where you look.** Open, show in folder, or move to the
  trash with a confirmation and undo, right from the map.
- **Fits your desktop.** Light and dark follow your system, with its
  accent color, and the map takes your own base16 color scheme.
- **At home on both.** heft for Mac is a native app of its own, with
  trackpad gestures, Quick Look and the menus you'd expect. Both draw the
  same map.

## Install

### Linux

Download `heft-<version>-linux-x86_64.tar.gz` from the
[releases](https://github.com/lead0lead/heft/releases) (glibc 2.36 or
newer: Debian 12, Ubuntu 22.10, Fedora 37 and later), then:

```sh
tar xzf heft-*-linux-x86_64.tar.gz
cd heft-*-linux-x86_64
./install.sh
```

It installs for your user into `~/.local`; `./install.sh --uninstall`
removes it again. To build from source, see
[Install](https://lead0lead.github.io/heft/install.html).

### macOS

Download `heft-<version>-macos.dmg` from the
[releases](https://github.com/lead0lead/heft/releases) (macOS 14 or
newer), and drag heft to Applications. The first time you open it, macOS
stops it, because it isn't registered with Apple. Go to System Settings >
Privacy & Security, scroll down, and click Open Anyway.
[heft for Mac](https://lead0lead.github.io/heft/macos.html) has the
details.

## Quick start

Open heft from your apps, or on Linux from a terminal with `heft` or
`heft ~/Videos`. It starts with your home folder.

1. Look: the folder under the crosshair is described in the panel on the
   right. Hover over any cell for its size.
2. Move: drag, scroll with two fingers, or click a folder to glide there.
   The Up arrow goes to the folder around it.
3. Switch disks: click the name at the top left, or the disk button on a
   Mac.
4. Make room: Delete (⌘⌫ on a Mac) moves what's under the crosshair to
   the trash, after asking. Undo puts it back.

## Help inside heft

On Linux, press **`?`**, or the `?` in the bottom left corner, for every
gesture and key; `man heft` has a summary in the terminal. On a Mac,
choose **Help > Gestures and Keys**.

## Documentation

The full guide is at **[lead0lead.github.io/heft](https://lead0lead.github.io/heft/)**.
[heft for Mac](https://lead0lead.github.io/heft/macos.html) has a page of
its own; for Linux there's
[getting around](https://lead0lead.github.io/heft/getting-around.html),
[disks and paths](https://lead0lead.github.io/heft/disks.html),
[making room](https://lead0lead.github.io/heft/making-room.html),
[themes](https://lead0lead.github.io/heft/themes.html) and
[saved scans](https://lead0lead.github.io/heft/saved-scans.html).

What changed in each version is in [CHANGELOG.md](CHANGELOG.md), and how
the code is put together in [ARCHITECTURE.md](ARCHITECTURE.md).

## Licence

heft is free software under the MIT License ([LICENSE](LICENSE)). The
licenses of the libraries in the heft binaries are in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
