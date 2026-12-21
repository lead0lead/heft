#!/bin/sh
# Pack a release archive from built binaries:
# heft-<version>-linux-<arch>.tar.gz with heft, heft-scan, the install
# script, man page, desktop entry, icons, README, LICENSE and third-party
# notices, and a .sha256 file next to it.
#
#   scripts/package.sh target/dist [outdir]
set -eu

binaries=${1:?usage: scripts/package.sh <folder with heft and heft-scan> [outdir]}
out=${2:-.}
root=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
name=heft-$version-linux-$(uname -m)

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
dir=$tmp/$name
mkdir "$dir"
install -m 755 "$binaries/heft" "$dir/heft"
install -m 755 "$binaries/heft-scan" "$dir/heft-scan"
install -m 755 "$root/scripts/install.sh" "$dir/install.sh"
for f in crates/heft/assets/heft.desktop crates/heft/assets/heft.svg \
    crates/heft/assets/heft-256.png docs/heft.1 README.md CHANGELOG.md LICENSE \
    THIRD_PARTY_NOTICES.md; do
    install -m 644 "$root/$f" "$dir/$(basename "$f")"
done

mkdir -p "$out"
out=$(cd "$out" && pwd)
# Same archive for the same files: fixed owner, order and times.
tar -C "$tmp" --owner=0 --group=0 --numeric-owner --sort=name \
    --mtime="@${SOURCE_DATE_EPOCH:-0}" -czf "$out/$name.tar.gz" "$name"
(cd "$out" && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
echo "$out/$name.tar.gz"
