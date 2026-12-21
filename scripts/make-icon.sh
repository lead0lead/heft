#!/bin/sh
# Render the 256 px icon crates/heft/assets/heft-256.png from heft.svg.
# Needs rsvg-convert (librsvg).
set -eu
assets="$(dirname "$0")/../crates/heft/assets"
rsvg-convert -w 256 -h 256 "$assets/heft.svg" -o "$assets/heft-256.png"
