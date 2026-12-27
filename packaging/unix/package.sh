#!/usr/bin/env bash
set -euo pipefail

build="$(cd "${1:?Usage: package.sh BUILD_DIRECTORY}" && pwd)"
version="$(<"$build/musea-version.txt")"
if [[ ! "$version" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
    echo "Invalid Musea version: $version" >&2
    exit 1
fi

arch=${2:-$(uname -m)}
[[ "$arch" != x64 ]] || arch=x86_64
case "$(uname -s):$arch" in
    Linux:x86_64) platform=linux-x64; extension=tar.gz ;;
    Darwin:arm64) platform=macos-arm64; extension=dmg ;;
    Darwin:x86_64) platform=macos-x64; extension=dmg ;;
    *) echo "Unsupported release platform: $(uname -s) $arch" >&2; exit 1 ;;
esac

name="Musea-$version-$platform"
work="$(mktemp -d "$build/package-XXXXXXXX")"
trap 'rm -rf -- "$work"' EXIT
stage="$work/$name"
artifact="$work/$name.$extension"
mkdir -p "$build/dist"
cmake --install "$build" --config Release --prefix "$stage"

if [[ "$platform" == linux-* ]]; then
    test -x "$stage/bin/Musea"
    test -f "$stage/share/applications/app.musea.player.desktop"
    media_plugin="$(find "$stage" -name libffmpegmediaplugin.so -print -quit)"
    if [[ -z "$media_plugin" ]]; then
        echo "The Qt FFmpeg media plugin is missing from the Linux installation." >&2
        exit 1
    fi
    dependencies="$(ldd "$media_plugin")"
    codec="$(grep -E '^[[:space:]]*libavcodec\.so\.' <<< "$dependencies" || true)"
    if [[ "$dependencies" == *"not found"* || "$codec" != *" => $stage/"* ]]; then
        printf 'Incomplete Linux media deployment.\n%s\n' "$dependencies" >&2
        exit 1
    fi
    tar -czf "$artifact" -C "$work" "$name"
else
    app="$stage/Musea.app"
    test -x "$app/Contents/MacOS/Musea"
    lipo "$app/Contents/MacOS/Musea" -verify_arch "$arch"
    codesign --force --deep --sign - "$app"
    codesign --verify --deep --strict "$app"
    ln -s /Applications "$stage/Applications"
    hdiutil create -volname Musea -srcfolder "$stage" -format UDZO "$artifact"
    hdiutil verify "$artifact"
fi

mv -f -- "$artifact" "$build/dist/"
printf 'Release asset: %s\n' "$build/dist/$name.$extension"
