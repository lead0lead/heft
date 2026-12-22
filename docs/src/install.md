# Install

This page is for Linux. On a Mac, see [heft for Mac](macos.md).

## From a release

Download `heft-<version>-linux-x86_64.tar.gz` from the
[releases](https://github.com/lead0lead/heft/releases). It runs on glibc
2.36 or newer: Debian 12, Ubuntu 22.10, Fedora 37 and later. Then:

```sh
tar xzf heft-*-linux-x86_64.tar.gz
cd heft-*-linux-x86_64
./install.sh
```

It installs for your user: `heft` and `heft-scan` in `~/.local/bin`, the
man page, the desktop entry and the icon in `~/.local/share`. Run it
again to update. `./install.sh --uninstall` removes it; your theme and
state stay.

## From source

heft is written in Rust. With a [Rust toolchain](https://rustup.rs):

```sh
git clone https://github.com/lead0lead/heft
cd heft
scripts/install.sh
```

That builds with the `dist` profile and installs the same files. To run
it without installing, `cargo run --release -p heft`.

On Debian and Ubuntu the build needs these packages:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev \
  libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
```

## What heft uses from the desktop

heft runs on Wayland and X11 and needs a GPU that wgpu can use (Vulkan,
or OpenGL with compute shaders). It works best with an
[XDG desktop portal](https://flatpak.github.io/xdg-desktop-portal/), as
GNOME, KDE and COSMIC have: heft reads the light or dark preference and
the accent color from it, and uses its "Open with" chooser. Moving to the
trash uses `gio`, which comes with GLib.
