#!/usr/bin/env bash
set -euo pipefail

: "${RELEASE_TAG:?}" "${ANDROID_KEYSTORE_BASE64:?}" "${ANDROID_KEY_ALIAS:?}"
: "${ANDROID_STORE_PASSWORD:?}" "${ANDROID_KEY_PASSWORD:?}"
unsigned=android/app/build/outputs/apk/release/app-release-unsigned.apk
output="dist/Musea-${RELEASE_TAG#v}-android.apk"
mkdir -p dist
keystore=$(mktemp "$RUNNER_TEMP/musea-signing.XXXXXXXX")
trap 'rm -f -- "$keystore"' EXIT
printf '%s' "$ANDROID_KEYSTORE_BASE64" | base64 --decode > "$keystore"
unset ANDROID_KEYSTORE_BASE64

apksigner sign --ks "$keystore" --ks-key-alias "$ANDROID_KEY_ALIAS" \
    --ks-pass env:ANDROID_STORE_PASSWORD --key-pass env:ANDROID_KEY_PASSWORD \
    --out "$output" "$unsigned"
apksigner verify --verbose "$output"
