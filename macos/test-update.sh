#!/bin/bash
# Check that heft can update itself: make an older copy of the app that
# build.sh --release made, serve that one as the update, and see whether
# the old copy becomes the new one. A release that can't update can't be
# repaired from afar.
#
#   macos/test-update.sh <file with the update key>
set -euo pipefail
key=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
image=heft-$version-macos.dmg
id=io.github.lead0lead.heft
port=8765

work=$(mktemp -d)
ditto build/heft.app "$work/heft.app"
plist=$work/heft.app/Contents/Info.plist
plutil -replace CFBundleVersion -string 0.0.1 "$plist"
plutil -replace CFBundleShortVersionString -string 0.0.1 "$plist"
plutil -replace SUFeedURL -string "http://localhost:$port/appcast.xml" "$plist"
plutil -insert NSAppTransportSecurity -json '{"NSAllowsLocalNetworking": true}' "$plist"
codesign --force --sign "${SIGN_AS:--}" --timestamp=none "$work/heft.app"

mkdir "$work/feed"
cp "build/$image" "$work/feed/"
signature=$(.build/artifacts/sparkle/Sparkle/bin/sign_update --ed-key-file "$key" -p "build/$image")
./appcast.py "$version" "build/$image" "$signature" |
    sed "s|https://github.com/lead0lead/heft/releases/download/v$version|http://localhost:$port|" \
        >"$work/feed/appcast.xml"
python3 -m http.server $port --bind 127.0.0.1 --directory "$work/feed" 2>"$work/requests" &
server=$!
trap 'kill $server' EXIT

defaults write $id welcomed -bool true
defaults write $id SUEnableAutomaticChecks -bool true
defaults write $id SUAutomaticallyUpdate -bool true
open "$work/heft.app" --args /usr/share
for _ in $(seq 30); do
    grep -q "GET /$image" "$work/requests" && break
    sleep 2
done
sleep 10
# It's put in place on the way out.
osascript -e "tell application id \"$id\" to quit"
for _ in $(seq 20); do
    now=$(plutil -extract CFBundleVersion raw "$plist" 2>/dev/null || true)
    if [ "$now" = "$version" ]; then
        codesign --verify --deep --strict "$work/heft.app"
        echo "updated from 0.0.1 to $now"
        exit
    fi
    sleep 2
done
echo "still at $now; the requests were:" >&2
cat "$work/requests" >&2
log show --last 3m --style compact --predicate 'process CONTAINS "heft" OR process == "Autoupdate"' |
    grep -i "sparkle\|update" | tail -40 >&2
exit 1
