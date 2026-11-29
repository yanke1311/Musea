#!/usr/bin/env bash
set -euo pipefail

platform="${1:?Usage: install-qt.sh linux|macos DESTINATION [ARCHIVE_DIRECTORY]}"
destination="${2:?Missing Qt destination}"
if command -v sha256sum >/dev/null; then
    checksum=(sha256sum -c -)
else
    checksum=(shasum -a 256 -c -)
fi

case "$platform" in
    linux)
        extractor=bsdtar
        host=linux_x64
        arch=linux_gcc_64
        suffix=Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64
        packages='qtbase 943023b929d0c08eafe7341700b5ed7601284410b7afd6093f950be291d1d7cd
qtdeclarative 0c719e17ea9fbd37aa615595149dca2578985656433f27bf2846cffe4b687d3e
qtmultimedia b6c9b59f045ac2325db66ad7cbf2b39e905e9ff901178c41cafee70a0728071a
qtsvg 22a7404505a2883c54556183f19adfff1cdbea30664e34bfd4171180802142e9
qttools 5d6f90961df3a1e5a57fac69bbbe6983860bad11c419a49736b84914588b4334
qttranslations bd10fbbce93b076d9bc29576f41e9ccbaf3f7782625f9bebb418d2d9b9f97c47
qtwayland 14c0dc4c8147cf9f7f64909b27ae5c9ab2aaa8ad6625bc2248c693c2a327ab5b
icu 1fdbcd67b1760f3a3f031c64637a9f19992aed2f35aa615e12a468f8c655d4da'
        ;;
    macos)
        extractor=/usr/bin/tar
        host=mac_x64
        arch=clang_64
        suffix=MacOS-MacOS_26-Clang-MacOS-MacOS_26-X86_64-ARM64
        packages='qtbase 1e0df66ed17ae97997971ff481983c5c0b7497a52ef52f699725701401fd80ee
qtdeclarative 6b070cade4201db28ed34f65331085c3916a718bc6a30ea24c2f57e67debacea
qtmultimedia 9536c3d91842c1d5eac0edbef32241f03121beeb3396ed3c6b93e39c6686e815
qtsvg 428c6d02a7bdaf832463aa97a19c1c0920a8e840c751499d05fa9e43dc69f172
qttools c503c114fbb96a2c2dad07fae4d195cb800ab498c9deb440c879e657ec14e8f8
qttranslations 274dd3952f8b8b2b42e3e10887cb228b67e4a004f4ea8f0adb538f24abc0b58a'
        ;;
    *) echo "Unsupported Qt platform: $platform" >&2; exit 1 ;;
esac

base="https://download.qt.io/online/qtsdkrepository/$host/desktop/qt6_6120/qt6_6120"
archives="${3:-$destination-archives}"
mkdir -p "$destination" "$archives"
while read -r module hash; do
    package=qt.qt6.6120
    filename="$module-$suffix"
    extract_to="$destination"
    case "$module" in
        qtmultimedia) package+=.addons.qtmultimedia ;;
        icu)
            filename=icu-linux-Rhel8.6-x86_64
            # The ICU archive has flat contents. QtCore looks beside itself in lib/.
            extract_to="$destination/lib"
            ;;
    esac
    filename="6.12.0-0-202609280346$filename.7z"
    archive="$archives/$filename"
    if [[ ! -f "$archive" ]]; then
        url="$base/$package.$arch/$filename"
        curl --fail --location --silent --show-error --retry 3 --retry-all-errors --max-time 900 \
            --output "$archive.download" "$url"
        printf '%s  %s\n' "$hash" "$archive.download" | "${checksum[@]}"
        mv -- "$archive.download" "$archive"
    else
        printf '%s  %s\n' "$hash" "$archive" | "${checksum[@]}"
    fi
    "$extractor" -xf "$archive" -C "$extract_to"
done <<< "$packages"

test -f "$destination/lib/cmake/Qt6/Qt6Config.cmake"
