#!/bin/bash
# Make the two keys heft for Mac is released with, once, and hand them to
# GitHub Actions as secrets:
#
# - an update key: heft only installs updates signed with it
# - a certificate for signing the app. It isn't Apple's, so macOS still
#   asks people to approve heft the first time, but it lets macOS see that
#   an update is the same app, which keeps its access to folders.
#
# Keep the folder this makes somewhere safe: without the update key, no
# copy of heft that's already installed can be updated again.
#
#   macos/make-keys.sh [--local] <new folder for the keys>
#
# With --local nothing goes to GitHub.
set -euo pipefail

upload=1
[ "${1:-}" = --local ] && { upload=; shift; }
keys=${1:?usage: macos/make-keys.sh [--local] <new folder for the keys>}
keys=$(cd "$(dirname "$keys")" && pwd)/$(basename "$keys")
root=$(cd "$(dirname "$0")/.." && pwd)
case "$keys/" in "$root"/*)
    echo "Choose a folder outside the repository." >&2
    exit 1 ;;
esac
umask 077
mkdir "$keys"

openssl genpkey -algorithm ed25519 -outform DER -out "$keys/update.der"
# Both halves end in the 32 bytes of the key itself.
tail -c 32 "$keys/update.der" | base64 >"$keys/update-key"
openssl pkey -inform DER -in "$keys/update.der" -pubout -outform DER | tail -c 32 | base64 \
    >"$keys/update-key.pub"

openssl rand -hex 24 >"$keys/certificate-password"
openssl req -x509 -newkey rsa:2048 -nodes -days 7300 -subj "/CN=heft" \
    -addext "basicConstraints=critical,CA:false" -addext "keyUsage=critical,digitalSignature" \
    -addext "extendedKeyUsage=critical,codeSigning" \
    -keyout "$keys/certificate.key" -out "$keys/certificate.pem" 2>/dev/null
# The keychain only reads the older encryption.
openssl pkcs12 -export -name heft -inkey "$keys/certificate.key" -in "$keys/certificate.pem" \
    -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1 \
    -passout "file:$keys/certificate-password" -out "$keys/certificate.p12"

if [ -n "$upload" ]; then
    cd "$root"
    gh secret set MAC_UPDATE_KEY <"$keys/update-key"
    base64 <"$keys/certificate.p12" | gh secret set MAC_CERTIFICATE
    gh secret set MAC_CERTIFICATE_PASSWORD <"$keys/certificate-password"
    install -m 644 "$keys/update-key.pub" macos/update-key.pub
    echo "Done. Commit macos/update-key.pub, and keep a copy of $keys somewhere safe."
fi
