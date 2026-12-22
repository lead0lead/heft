#!/bin/bash
# Build heft.app, and with --release what a release needs: both kinds of
# Mac in one app, the update key, and a disk image. Everything goes to
# macos/build. Needs Xcode 16 or newer and Rust.
#
#   macos/build.sh [--release]
#
# SIGN_AS names the certificate to sign with (its SHA-1, from the
# keychain). Without it the app is signed ad hoc, which runs fine, but
# macOS then asks for access to folders again after every build.
set -euo pipefail
cd "$(dirname "$0")"

release=
[ "${1:-}" = --release ] && release=1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
archs=$(uname -m)
[ -n "$release" ] && archs="arm64 x86_64"
export MACOSX_DEPLOYMENT_TARGET=14.0

rm -rf build
mkdir -p build/lib
binaries=()
for arch in $archs; do
    target=${arch/arm64/aarch64}-apple-darwin
    rustup target add "$target"
    cargo build --locked --profile dist -p heft-mac-core --target "$target"
    cp "../target/$target/dist/libheft_core.a" build/lib/
    # The linker doesn't notice a new library by itself.
    rm -f ".build/$arch-apple-macosx/release/Heft"
    swift build -c release --arch "$arch"
    cp ".build/$arch-apple-macosx/release/Heft" "build/heft-$arch"
    binaries+=("build/heft-$arch")
done

app=build/heft.app/Contents
mkdir -p "$app/MacOS" "$app/Resources" "$app/Frameworks"
lipo -create "${binaries[@]}" -output "$app/MacOS/heft"
strip -x "$app/MacOS/heft"
rm "${binaries[@]}"

cp Resources/Info.plist "$app/Info.plist"
plutil -replace CFBundleShortVersionString -string "$version" "$app/Info.plist"
plutil -replace CFBundleVersion -string "$version" "$app/Info.plist"
if [ -n "$release" ] && [ -f update-key.pub ]; then
    plutil -insert SUPublicEDKey -string "$(cat update-key.pub)" "$app/Info.plist"
fi

mkdir build/heft.iconset
for size in 16 32 128 256 512; do
    sips -z $size $size Resources/heft.png \
        --out "build/heft.iconset/icon_${size}x$size.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) Resources/heft.png \
        --out "build/heft.iconset/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns build/heft.iconset -o "$app/Resources/heft.icns"

sparkle=.build/artifacts/sparkle/Sparkle
framework=$app/Frameworks/Sparkle.framework
cp ../LICENSE ../THIRD_PARTY_NOTICES.md "$app/Resources/"
cp "$sparkle/LICENSE" "$app/Resources/Sparkle-LICENSE"
ditto "$sparkle/Sparkle.xcframework/macos-arm64_x86_64/Sparkle.framework" "$framework"
# Only for building against it, and for sandboxed apps.
for part in Headers PrivateHeaders Modules XPCServices; do
    rm -rf "${framework:?}/$part" "${framework:?}/Versions/B/$part"
done

# From the inside out: each signature covers what's in it.
for part in "$framework/Versions/B/Autoupdate" "$framework/Versions/B/Updater.app" \
    "$framework" build/heft.app; do
    codesign --force --sign "${SIGN_AS:--}" --timestamp=none "$part"
done
codesign --verify --deep --strict build/heft.app

if [ -n "$release" ]; then
    image=build/heft-$version-macos.dmg
    mkdir build/image
    ditto build/heft.app build/image/heft.app
    ln -s /Applications build/image/Applications
    # Now and then something still holds on to the image for a moment.
    for try in 1 2 3; do
        hdiutil create -volname heft -srcfolder build/image -fs HFS+ -format ULFO -ov "$image" && break
        sleep 5
    done
    (cd build && shasum -a 256 "heft-$version-macos.dmg" >"heft-$version-macos.dmg.sha256")
fi
echo "macos/build/heft.app"
