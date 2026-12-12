#!/usr/bin/env bash
set -euo pipefail

apk=${1:?Expected APK path}
badging=$(aapt2 dump badging "$apk")
package=$(head -n 1 <<< "$badging")
echo "$package"
[[ "$package" == "package: name='app.musea.player' "* ]]
if [[ -n "${RELEASE_TAG:-}" ]]; then
    [[ "$RELEASE_TAG" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
    [[ "$package" == *"versionName='${RELEASE_TAG#v}'"* ]] || {
        echo "APK version does not match $RELEASE_TAG" >&2
        exit 1
    }
fi

zipalign -c -P 16 4 "$apk"
for abi in arm64-v8a x86_64; do
    for lib in libmusea_android.so libc++_shared.so libjnidispatch.so; do
        unzip -tq "$apk" "lib/$abi/$lib"
    done
done
