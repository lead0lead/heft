#!/bin/sh
# Install heft for the current user: heft and heft-scan in ~/.local/bin,
# the man page, desktop entry and icon in ~/.local/share. From a release
# archive it installs the included binaries; in the source tree it builds
# them first (dist profile). Run it again to update.
#
#   ./install.sh                 install
#   ./install.sh --uninstall     remove what it installed (not your theme
#                                or state)
set -eu

uninstall=false
for arg in "$@"; do
    case $arg in
        --uninstall) uninstall=true ;;
        -h | --help) sed -n '2,10s/^# \{0,1\}//p' "$0"; exit 0 ;;
        *) echo "unknown option: $arg" >&2; exit 2 ;;
    esac
done

bin=$HOME/.local/bin
data=${XDG_DATA_HOME:-$HOME/.local/share}
config=${XDG_CONFIG_HOME:-$HOME/.config}
targets="$bin/heft $bin/heft-scan $data/man/man1/heft.1 $data/applications/heft.desktop
$data/icons/hicolor/scalable/apps/heft.svg $data/icons/hicolor/256x256/apps/heft.png"

if $uninstall; then
    for f in $targets; do
        [ -e "$f" ] && rm "$f" && echo "removed $f"
    done
    update-desktop-database "$data/applications" 2>/dev/null || true
    echo "heft's theme and state are kept: $config/heft, ${XDG_STATE_HOME:-$HOME/.local/state}/heft"
    exit 0
fi

here=$(cd "$(dirname "$0")" && pwd)
if [ -x "$here/heft" ] && [ -f "$here/heft.desktop" ]; then
    # An unpacked release archive.
    binaries=$here
    assets=$here
    manpage=$here/heft.1
else
    root=$(cd "$here/.." && pwd)
    cargo build --manifest-path "$root/Cargo.toml" --profile dist -p heft -p heft-scan
    binaries=$root/target/dist
    assets=$root/crates/heft/assets
    manpage=$root/docs/heft.1
fi

# Copy, then rename: a running heft keeps its file, nothing is half written.
install_file() { # <mode> <source> <target>
    mkdir -p "$(dirname "$3")"
    cp "$2" "$3.new"
    chmod "$1" "$3.new"
    mv "$3.new" "$3"
}
install_file 755 "$binaries/heft" "$bin/heft"
install_file 755 "$binaries/heft-scan" "$bin/heft-scan"
install_file 644 "$manpage" "$data/man/man1/heft.1"
install_file 644 "$assets/heft.desktop" "$data/applications/heft.desktop"
install_file 644 "$assets/heft.svg" "$data/icons/hicolor/scalable/apps/heft.svg"
install_file 644 "$assets/heft-256.png" "$data/icons/hicolor/256x256/apps/heft.png"

# Optional: desktops without the MIME cache read the entries directly.
update-desktop-database "$data/applications" 2>/dev/null || true
# Refresh an icon cache that is there; don't create one (a cache that
# other programs don't update would hide their icons).
if [ -f "$data/icons/hicolor/icon-theme.cache" ]; then
    gtk-update-icon-cache -q "$data/icons/hicolor" 2>/dev/null || true
fi

echo "installed: $("$bin/heft" --version)"
case :$PATH: in
    *:"$bin":*) ;;
    *) echo "note: $bin is not on PATH" >&2 ;;
esac
