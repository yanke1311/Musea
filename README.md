<p align="center">
  <img src="desktop/icons/musea.png" width="120" alt="Musea">
</p>

<h1 align="center">Musea</h1>

<p align="center">A desktop music player for Bilibili video audio</p>

<p align="center">
  <a href="https://github.com/yanke1311/Musea/releases/latest"><img src="https://img.shields.io/github/v/release/yanke1311/Musea?logo=github" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey" alt="Platform">
</p>

[简体中文](README-zh.md)

Search for videos, listen to their audio, and manage a local queue and playlists. Musea uses Qt Quick without a WebView or browser engine. It runs on Windows, macOS, and Linux.

## Download

Get an installer or archive from [Releases](https://github.com/yanke1311/Musea/releases/latest).

| Platform | File |
|---|---|
| Windows x64 | `Musea-<version>-windows-x64-setup.exe` |
| Linux x64 (built on Ubuntu 24.04) | `Musea-<version>-linux-x64.tar.gz` |
| macOS Apple Silicon | `Musea-<version>-macos-arm64.dmg` |
| macOS Intel | `Musea-<version>-macos-x64.dmg` |

The features below describe the current source, not necessarily the downloadable release. `v0.1.1` does not include favorites, and only its Windows x64 build has **Settings → Check for Updates** (`设置 → 检查更新`). The current source provides that option on all three platforms and opens the release page for manual download. Online sources only appear after sign-in and while enabled. Desktop builds support QR sign-in for Bilibili, QQ Music and NetEase Cloud Music. The latter two use unofficial APIs for search, daily recommendations, playlists and charts. The desktop player requests standard-quality audio and supports authorized MP4 videos from both platforms. Related videos play as separate queue entries with their own audio and timeline. Availability depends on platform permissions. macOS and Windows store each session separately in the system credential store. Disabling a source keeps the session, signing out removes it. Linux sessions last until exit.

**Database upgrade.** Opening a v1–v3 library creates a consistent backup beside `musea.db` before the transaction migrates it to v4. To return to an older build, close Musea and restore that backup in a separate data directory. Keep the newer database and its sidecar files together. New changes made after migration are absent from the backup.

### Upgrade and rollback

- The `v0.1.0` database, appearance settings, and cover cache are no longer imported automatically. The original files are not deleted.
- When upgrading from `v0.1.1`, Musea updates `musea.db` in place. Close Musea and back up the entire `Musea/data/` directory before first running the new version. The usual locations are `%LOCALAPPDATA%\Musea\data\` on Windows, `~/Library/Application Support/Musea/data/` on macOS, and `$XDG_DATA_HOME/Musea/data/` on Linux (default: `~/.local/share/Musea/data/`).
- `v0.1.1` cannot open the upgraded database. To roll back, close the newer version, put its data aside, and restore the pre-upgrade backup. Favorites and queue changes made after the backup will not appear in the old version.

## Features

| Feature | Details |
|---|---|
| Discovery | Music videos and creators from active sources, with configurable curated fallback and listening notes. |
| Search | Find Bilibili videos by song, artist, or uploader, with pages of results. |
| Link import | Paste a BV ID or a full video link, with the option to import a specific part. |
| Playback | Play, pause, seek, move between tracks, change volume and play order. The queue, position, and volume are restored after restart. |
| Video parts | Browse a video's parts, play one, or queue them together. |
| Playlists and favorites | Local SQLite playlists. Add favorites from the player, queue, or home recommendations, or play all favorites. |
| Comments | Browse comments and replies in the player. Sign in by QR code when required. |
| Subtitles | Read existing Bilibili AI or closed captions. Sign in for restricted subtitles. |
| Lyrics | The player and always-on-top desktop window share synchronized lyrics from QQ Music or NetEase Cloud Music by track ID, including translations when timestamps match. Bilibili uses its own subtitles. |
| Sign-in | Sign in to Bilibili by QR code. macOS and Windows restore the session from the system credential store. |
| Interface | Redesigned three-column layout, immersive playback, customizable theme colors, immersive title bars on Windows and Linux, and reduced motion. |

## Architecture

- **Rust core (`core/`):** Bilibili search and audio resolution, a local media proxy, playback state, queues, and SQLite storage. No Qt dependency.
- **C++ bridge (`desktop/*.cpp`):** Qt objects, threads, and models connect to Rust through `cxx`. Network and database work run off the UI thread.
- **Qt 6 / QML (`desktop/qml/`):** Windows, interface, and playback through Qt Multimedia.
- **Build:** CMake and Cargo, with Corrosion linking the Rust library. The [release workflow](.github/workflows/release.yml) builds, tests, and packages Windows, macOS, Linux, and Android. Configure [Android signing](packaging/android/README.md) before the first tagged Android release.

## Notes

- Musea is not affiliated with Bilibili. It is provided for learning and discussion. Follow the platform's terms when using it.
- Audio and metadata rely on Bilibili's public interfaces. Changes to those interfaces or to copyright policy may affect playback and other features.
- Playlists, queues, and settings are stored locally. Sign-in credentials are stored in the system credential store on Windows and macOS, not on Linux.

## License

Musea is licensed under the [MIT License](LICENSE). The bundled Source Han Sans font is licensed under the [SIL Open Font License](desktop/fonts/OFL-Source-Han-Sans.txt).
