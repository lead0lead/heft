#!/bin/bash
# Go through the app that build.sh made by its keys, with a picture of each
# step, and check that the Trash and its undo do what they say.
#
#   macos/test-app.sh <folder for the screenshots>
set -euo pipefail
mkdir -p "$1"
shots=$(cd "$1" && pwd)
cd "$(dirname "$0")"
id=io.github.lead0lead.heft
app=$PWD/build/heft.app
work=$(mktemp -d "$HOME/heft-test.XXXXXX")

shot() { screencapture -x "$shots/$1.png"; }
keys() { osascript -e "tell application \"System Events\" to $1"; sleep 2; }
quit() { osascript -e "tell application id \"$id\" to quit"; sleep 2; }
start() { open -n "$app" --args "$@"; sleep 6; }

(cd .. && cargo run --release -p heft-fixture -- -o "$work/home.json")

defaults delete $id 2>/dev/null || true
if [ -n "${CI:-}" ]; then
    # Apps on the runners can read everything; heft takes this file as the
    # sign of it.
    access="$HOME/Library/Application Support/com.apple.TCC/TCC.db"
    chmod 000 "$access" || echo "no way to take access away here"
    start
    shot 1-welcome
    keys 'key code 53'
    shot 1-without-access
    quit
    chmod 644 "$access" || true
fi

defaults write $id welcomed -bool true
defaults write $id appearance dark
start "$work/home.json"
shot 2-dark
keys 'key code 125'
shot 3-down
keys 'keystroke "c" using {command down, shift down}'
shot 4-disks
quit

defaults write $id appearance light
defaults write $id hintSeen -bool true
start "$work/home.json"
shot 2-light
keys 'key code 125'
keys 'key code 125'
shot 3-light-down
quit
start /Applications
keys 'keystroke "g" using {command down, shift down}'
keys 'keystroke "/Appl"'
keys 'key code 48'
shot 5-go-to-folder
keys 'key code 36'
sleep 3
shot 5-gone
quit

mkdir "$work/things"
dd if=/dev/urandom of="$work/things/large.bin" bs=1m count=40 2>/dev/null
dd if=/dev/urandom of="$work/things/small.bin" bs=1m count=5 2>/dev/null
start "$work/things"
keys 'key code 125'
shot 6-file
keys 'keystroke "," using command down'
shot 7-settings
keys 'keystroke "w" using command down'
keys 'key code 51 using command down'
shot 8-trash
# Return must not confirm it.
keys 'key code 36'
[ -e "$work/things/large.bin" ] || { echo "Return moved it to the Trash" >&2; exit 1; }
keys 'tell process "heft" to click button "Move to Trash" of sheet 1 of window 1'
shot 9-trashed
[ ! -e "$work/things/large.bin" ] || { echo "it didn't go to the Trash" >&2; exit 1; }
keys 'keystroke "z" using command down'
shot 10-undone
[ -e "$work/things/large.bin" ] || { echo "undo didn't put it back" >&2; exit 1; }
quit
echo "the Trash and its undo work"
