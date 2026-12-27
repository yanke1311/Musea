<p align="center">
  <img src="desktop/icons/musea.png" width="120" alt="幕声 Musea">
</p>

<h1 align="center">幕声 Musea</h1>

<p align="center">
  以 B 站视频音轨为核心的独立桌面音乐客户端
</p>

<p align="center">
  <a href="https://github.com/yanke1311/Musea/releases/latest"><img src="https://img.shields.io/github/v/release/yanke1311/Musea?logo=github" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey" alt="Platform">
</p>

[English](README.md)

搜索视频、播放音频、管理播放队列和本地歌单。无需 WebView，也不依赖浏览器内核，Qt Quick 原生界面，浅色三栏布局与沉浸式播放页。支持 Windows、macOS 和 Linux。

## 下载

安装包在 [Releases](https://github.com/yanke1311/Musea/releases/latest) 提供：

| 平台 | 安装包 |
|---|---|
| Windows x64 | `Musea-<版本>-windows-x64-setup.exe` |
| Linux x64（Ubuntu 24.04 构建） | `Musea-<版本>-linux-x64.tar.gz` |
| macOS Apple Silicon | `Musea-<版本>-macos-arm64.dmg` |
| macOS Intel | `Musea-<版本>-macos-x64.dmg` |

本文介绍当前源码，已发布安装包的功能以 [Releases](https://github.com/yanke1311/Musea/releases/latest) 为准。只有启用并登录的平台才参与搜索和发现。桌面端支持 B 站、QQ 音乐和网易云音乐扫码登录。后两者通过非官方接口提供搜索、每日推荐、歌单与榜单，按登录账号的实际权限请求标准音质，在 Musea 的统一队列中播放。macOS 与 Windows 按平台保存登录态到系统凭据库，停用插件保留凭证，退出账号时删除。Linux 仅本次运行有效。

**数据库升级提示**　首次打开 v1 至 v3 的曲库时，会先在 `musea.db` 同目录创建一致性备份，再通过事务升级到 v4。旧版无法直接打开 v4。如需降级，先关闭应用并保留新版数据库及其配套文件，再使用升级前的备份恢复。备份不含升级后的新增记录。

### 升级与回退

- `v0.1.0` 的数据库、外观设置和封面缓存不再自动导入，原文件不会被删除。
- 从 `v0.1.1` 升级时，新版会原地更新 `musea.db`。首次运行新版前，请退出 Musea 并备份整个 `Musea/data/` 目录。Windows 通常位于 `%LOCALAPPDATA%\Musea\data\`，macOS 位于 `~/Library/Application Support/Musea/data/`，Linux 位于 `$XDG_DATA_HOME/Musea/data/`（默认 `~/.local/share/Musea/data/`）。
- `v0.1.1` 无法打开已升级的数据库。回退时，请退出新版，另外保存新版数据，再恢复升级前的备份；备份后新增的收藏或队列变化不会出现在旧版中。

## 功能

| 能力 | 说明 |
|---|---|
| 音乐发现 | 音乐现场优先展示已登录平台的视频，现场音频补位。可调整内置精品比例。 |
| 相关视频 | QQ 音乐和网易云歌曲可按歌手和歌名查找 MV。选中的视频使用独立队列条目和自身音轨，能否播放取决于平台授权与格式。 |
| 搜索 | 按歌名、歌手或 UP 主搜索 B 站视频，支持翻页 |
| 链接导入 | 粘贴 BV 号或完整视频链接，可指定导入某一分 P |
| 播放 | 播放／暂停、拖动进度、上下首、音量、播放顺序；重启后恢复队列、进度与音量 |
| 选集 | 查看同一 BV 的分 P 列表，点播单 P 或整组入队 |
| 歌单与收藏 | 本地 SQLite 歌单；播放条、队列和首页推荐可加红心，收藏页支持播放全部 |
| 评论 | 播放页分页查看视频评论及回复，未登录提示扫码 |
| 字幕 | 读取 B 站已有 AI 或 CC 字幕；受限字幕扫码登录后重试 |
| 歌词 | QQ 音乐和网易云音乐按原平台歌曲 ID 读取逐行歌词，合并时间戳匹配的译文。沉浸播放页与置顶桌面歌词共用同一时间轴。 |
| 登录 | 应用内扫码登录 B 站；macOS 和 Windows 通过系统凭据库恢复登录态 |
| 界面 | 全新三栏布局、沉浸式播放页、自定义主题色、Windows 和 Linux 沉浸式标题栏与减少动效 |

## 技术架构

- **Rust 核心（`core/`）**：B 站搜索与音源解析、loopback 媒体代理、播放会话状态机、队列与 SQLite 存储。无 Qt 依赖。
- **C++ 适配层（`desktop/*.cpp`）**：Qt 对象／线程／模型与 Rust 核心之间的桥接，使用 `cxx` 生成绑定；独立 Worker 线程跑网络与数据库，不阻塞 GUI。
- **Qt 6 / QML（`desktop/qml/`）**：窗口、界面与 Qt Multimedia 播放器。
- **构建**：CMake + Cargo，用 Corrosion 把 Rust 静态库接入 CMake 目标。[发布工作流](.github/workflows/release.yml) 构建、测试并打包 Windows、macOS、Linux 和 Android。首次发布 Android 前请先配置[签名密钥](packaging/android/README.md)。

## 声明

- 本项目与哔哩哔哩官方无关，仅供学习交流，使用时请遵守平台相关条款。
- 音源与元数据依赖 B 站公开接口，接口或版权策略变动可能影响功能。
- 歌单、队列和设置保存在本地用户数据目录；登录凭据保存在系统凭据库（Linux 除外）。

## 许可证

本项目以 [MIT](LICENSE) 许可证发布。内嵌的思源黑体依 SIL Open Font License 授权，许可文本见 `desktop/fonts/OFL-Source-Han-Sans.txt`。
