# 幕声 Musea

以 B 站视频音轨为核心的独立桌面音乐客户端。搜索视频、播放音频、管理播放队列和本地歌单，无需 WebView，也不依赖浏览器内核。可在 macOS、Windows 和 Linux 上从源码构建。

## 功能现状

| 能力 | 说明 |
|---|---|
| 音乐发现 | 首页免登录展示音乐精选、找艺人、听歌来信；可换一组、刷新 |
| 搜索 | 顶部搜索框按歌名、歌手或 UP 主搜索 B 站视频，支持翻页；区分搜索中／无结果／失败 |
| 链接导入 | 粘贴 BV 号或完整视频链接；`?p=N` 只导入指定分 P，缺省取第一 P |
| 播放 | 播放／暂停、拖动进度、上下首、重试、音量、播放顺序；队尾不自动循环；失败停留当前条目 |
| 选集 | 从搜索结果或首页查看同一 BV 的分 P 列表，点播单 P 或整组入队 |
| 歌单与队列 | 本地 SQLite 歌单，保存队列为歌单、加入队列、删除歌单；重启后恢复队列、进度与音量 |
| 评论 | 播放页分页查看视频评论及回复，未登录提示扫码 |
| 字幕 | 「AI」按当前 BV / CID 读取 B 站已有 AI 或 CC 字幕；受限字幕扫码登录后重试 |
| 歌词 | 「词」打开置顶桌面歌词；沉浸页可从 LRCLIB 按歌名／演唱者／时长匹配同步歌词 |
| 登录 | 应用内扫码登录 B 站。macOS 和 Windows 通过系统凭据库恢复登录态，Linux 每次启动后需重新扫码 |
| 界面 | 浅色三栏布局、沉浸式播放页（封面柔化背景、旋转唱片、320ms 过渡）、可切换主题与减少动效 |

**未实现／待验证：** 个性化推荐、封面主色真实提取、随机播放、音质切换、自动下载并安装更新、移动端。

## 技术架构

- **Rust 核心（`core/`）**：B 站搜索与音源解析、loopback 媒体代理、播放会话状态机、队列与 SQLite 存储。无 Qt 依赖。
- **C++ 适配层（`desktop/*.cpp`）**：Qt 对象／线程／模型与 Rust 核心之间的桥接，使用 `cxx` 生成绑定；独立 Worker 线程跑网络与数据库，不阻塞 GUI。
- **Qt 6 / QML（`desktop/qml/`）**：窗口、界面与 Qt Multimedia 播放器。
- **构建**：CMake + Cargo，用 Corrosion 把 Rust 静态库接入 CMake 目标。

## 环境要求

| 依赖 | 版本要求 | 备注 |
|---|---|---|
| Rust | stable（edition 2024，实测 1.95） | `rustup` 安装；`Cargo.lock` 已锁定依赖 |
| CMake | 3.24+ | |
| Qt | 6.12 LTS | 必需模块：`Quick`、`QuickControls2`、`Multimedia`、`Concurrent`、`Network` |
| C++ 编译器 | C++17 | macOS 需 Apple Clang 和系统框架，Windows 需 MSVC 和 Windows SDK，Linux 可用 GCC |
| Git | 任意较新版本 | 首次 CMake 配置会联网拉取 Corrosion v0.5.2 |

> 两个大字体文件 `desktop/fonts/SourceHanSans{CN,JP}-VF.otf` 通过 Qt Resources（`BIG_RESOURCES`、`--threshold 0`）**嵌入可执行文件**，属于构建必需资源，不要删除。字体依 SIL Open Font License 授权，许可文本见 `desktop/fonts/OFL-Source-Han-Sans.txt`。

### macOS 特别说明

- 需要 Xcode Command Line Tools（`xcode-select --install`）或完整 Xcode。
- 推荐 Homebrew 安装 Qt：`brew install qt@6`。
- 本仓库**刻意不提交** `.cargo/config.toml`（它指向本机的 Homebrew LLVM 22）。如果系统 Apple clang 版本较旧导致 Rust 依赖（如 `cxx`、`rusqlite bundled`）编译失败，自行安装较新 clang 并指定：

```bash
brew install llvm
export CC="$(brew --prefix llvm)/bin/clang"
export CXX="$(brew --prefix llvm)/bin/clang++"
```

- 若链接时提示 "built for newer macOS version"，统一部署目标即可：在 CMake 命令后追加 `-DCMAKE_OSX_DEPLOYMENT_TARGET=<目标版本>`，并让 Rust target 使用相同 SDK。

### Windows 特别说明

- 安装 Visual Studio 2022 或 2026 的 C++ 桌面开发工具和 Windows SDK。以下 x64 命令使用 Rust 的 `x86_64-pc-windows-msvc` 工具链。
- 用 Qt 官方在线安装器安装 Qt 6.12 的 **MSVC x64** 套件和 Qt Multimedia。
- CMake 自动链接 Windows SDK 的 `advapi32` 和 `bcrypt`，用于系统凭据与 Rust 依赖的随机数接口。

### Linux 特别说明

- 安装 Qt 6.12 开发包、Qt Multimedia 的 FFmpeg 后端、GCC 和 Ninja。需要原生 Wayland 启动时，安装同版本的 Qt Wayland 客户端插件。
- 安装 `patchelf` 并确保 CMake 能从 `PATH` 找到它。执行 `cmake --install` 时，Qt 用它为部署的插件写入 RPATH。要一并部署 Qt 自带的译文，还需要 Qt Linguist 工具中的 `lconvert`。
- Qt SDK 自带的 XCB、Wayland 平台插件会进入安装目录。运行还需要对应的图形会话、系统图形和音频库。

## 编译

在项目根目录执行。如果 CMake 找不到 Qt 6.12，通过 `CMAKE_PREFIX_PATH` 指定其安装目录。

**1. Rust 自检（可选但推荐）**

```bash
cargo test --workspace --locked
```

**2. CMake 配置**（首次会联网获取 Corrosion）

macOS（Homebrew）

```bash
cmake -S . -B build-musea -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_PREFIX_PATH="$(brew --prefix qt@6)"
```

Windows（PowerShell，以下示例使用 VS 2026 和 CMake 4.2+）

```powershell
cmake -S . -B build-musea -G "Visual Studio 18 2026" -A x64 `
  -DCMAKE_PREFIX_PATH="C:\Qt\6.12.0\msvc2022_64"
```

使用 VS 2022 时，将生成器改为 `Visual Studio 17 2022`。Qt 路径以安装器实际生成的目录为准。 [CMake 生成器文档](https://cmake.org/cmake/help/v4.2/generator/Visual%20Studio%2018%202026.html)

Linux（系统安装的 Qt）

```bash
cmake -S . -B build-musea -G Ninja -DCMAKE_BUILD_TYPE=Release
```

使用独立安装的 Qt SDK 时，追加 `-DCMAKE_PREFIX_PATH=/path/to/qt/6.12.0/gcc_64`。

**3. 构建**

```bash
cmake --build build-musea --config Release -j4
```

调试时，单配置生成器在配置阶段设置 `-DCMAKE_BUILD_TYPE=Debug`，多配置生成器在构建时使用 `--config Debug`。

| 平台 | 路径 |
|---|---|
| macOS | `build-musea/Musea.app` |
| Windows | `build-musea/Release/Musea.exe`（路径随生成器与配置变化） |
| Linux | `build-musea/bin/Musea`（Ninja 单配置生成器） |

**4. 安装／部署（可选）**

CMake 通过 `qt_generate_deploy_qml_app_script` 部署 QML 模块和运行时插件。

```bash
cmake --install build-musea --config Release --prefix ./install
```

### 本地打包

安装 Inno Setup 6 并完成 Windows x64 Release 构建后，在 PowerShell 中运行下列命令。

```powershell
./packaging/windows/package.ps1 -BuildDirectory build-musea
```

脚本把部署目录打包为 `build-musea/dist/Musea-<版本>-windows-x64-setup.exe`。如果 `ISCC.exe` 安装在其他位置，可用 `-InnoCompiler` 指定路径。安装包带上 Qt 和应用所需的 MSVC 运行库，按当前用户安装，沿用同一个应用标识和安装目录覆盖升级。歌单、队列和设置存放在用户数据目录。

在 Linux 或 macOS 上完成原生 Release 构建后，可在项目根目录运行下列命令。

```bash
bash packaging/unix/package.sh build-musea
```

Linux 生成 `tar.gz`，解压后运行其中的 `bin/Musea`。macOS 生成 `dmg`，打开后把 Musea 拖到「应用程序」。macOS 镜像使用临时签名，公开分发时的 Developer ID 签名和公证需另行配置。所有本地包均输出到构建目录的 `dist/`。

### GitHub 发版

**手动构建测试包**。在 GitHub 打开「Actions → Desktop release → Run workflow」，选择要构建的分支并运行。无需打标签。构建完成后，在本次运行的「Artifacts」下载下列四份产物。手动运行只上传 Actions 产物。

**正式发布**。确认 `CMakeLists.txt` 的项目版本号和要发布的提交已推送到 GitHub，然后创建并推送匹配的版本标签。以 `0.1.0` 为例，在同步后的 `main` 上执行下面两条命令。

```bash
git tag -a v0.1.0 -m "Musea 0.1.0"
git push origin v0.1.0
```

GitHub Actions 在原生 runner 上构建并测试。四份产物全部就绪后，工作流会生成发布说明并自动发布同一个正式 Release，可在仓库的「Releases」下载。

| 平台 | 构建产物 |
|---|---|
| Windows x64 | `Musea-<版本>-windows-x64-setup.exe` |
| Linux x64（Ubuntu 24.04 构建） | `Musea-<版本>-linux-x64.tar.gz` |
| macOS Apple Silicon | `Musea-<版本>-macos-arm64.dmg` |
| macOS Intel | `Musea-<版本>-macos-x64.dmg` |

Windows x64 版在「设置 → 检查更新」查询公开的 GitHub 正式 Release。发现带 Windows x64 安装包的较新版本时，会显示版本号和更新说明摘要，可打开 Release 页查看全文并下载。草稿、预发行版和私有 Release 不会出现在未登录客户端的检查结果中。

## 运行与使用

### 启动

在安装目录启动。macOS 打开 `install/Musea.app`，Windows 打开 `install\bin\Musea.exe`，Linux 运行 `./install/bin/Musea`。直接启动 Windows 构建目录中的 exe 时，需要把 Qt SDK 的 `bin` 加入 `PATH`。首次启动无需登录，首页会展示免登录的音乐精选。

### 界面分区

固定侧栏（用户卡片、导航、自建歌单）+ 顶部栏（前进后退、搜索框、导入链接、登录入口）+ 内容区（首页／搜索／歌单）+ 常驻底部播放栏。点击封面进入沉浸式播放页。

### 搜索与导入

1. 在顶部搜索框输入歌名、歌手或 UP 主，回车。结果卡片显示标题、UP 主、封面与时长。
2. 点击卡片的播放按钮：把默认第一 P 加入队列并立即取音轨播放；「更多操作 → 加入队列」只入队、不打断当前播放。
3. 点击「查看选集」展开该 BV 的分 P 列表，可点播指定 P 或整组入队。
4. 顶部「导入链接」可粘贴 B 站视频链接或 BV 号；带 `?p=N` 时只处理该分 P。
5. 搜索结果支持上一页／下一页；翻页失败会保留当前结果。

### 播放控制

底部播放栏提供播放／暂停、上一首／下一首、进度拖动、音量、播放顺序，以及「词」（桌面歌词）、评论、更多操作（复制 BV 号、查看选集等）。沉浸页支持按封面派生的柔化背景、旋转唱片与迷你控制条；展开／收起共用同一播放器，不重载音源。

- 灰色按钮表示当前不可用（如队首无上一首）。
- 取源失败会停留在当前条目并显示原因，可点「重试」或手动跳过。
- 队尾不自动循环；移除当前条目会停止播放。

### 歌词、字幕与评论

- **歌词**：沉浸页可手动填写歌名／演唱者，从 LRCLIB 查找同步歌词（按歌名、演唱者、时长匹配）；迟到结果按会话丢弃。设置中可开关「显示沉浸页歌词」并调整字号。
- **字幕**：播放页「AI」按当前 BV / CID 读取 B 站已有 AI 或 CC 字幕；若字幕受限，扫码登录后重试。
- **评论**：播放页评论入口可分页查看评论与回复，未登录会提示先登录。

### 登录与账号

顶部栏登录入口打开扫码对话框，用 B 站 App 扫码并在手机上确认。二维码过期可「刷新二维码」。登录后可从头像入口退出。macOS 和 Windows 把登录态存到系统凭据库，Linux 的登录态仅在本次运行中有效。

### 本地歌单

在「歌单」页点「保存队列为歌单」把当前队列存为命名歌单；歌单条目右键可「加入队列」或「删除歌单」。应用数据目录：

| 平台 | 数据目录（通常为） |
|---|---|
| macOS | `~/Library/Application Support/Musea/data/`，数据库 `musea.db` |
| Windows | `%LOCALAPPDATA%\Musea\data\`，数据库 `musea.db` |
| Linux | `$XDG_DATA_HOME/Musea/data/`，默认在 `~/.local/share/Musea/data/`，数据库 `musea.db` |

从改名前的 Musea 升级时，首次启动会复制数据库和外观设置。已有的 Musea 文件优先，旧数据库和设置保留作备份。启动封面缓存会移到系统缓存目录的 `Musea/startup-v1/`，移动失败时会重新生成。

### 快捷键

| 快捷键 | 作用 |
|---|---|
| `Esc` | 从沉浸式播放页返回（弹窗打开时先关闭弹窗） |
| `Cmd+,` / `Ctrl+,`（StandardKey.Preferences） | 打开设置 |

设置中可调整：播放顺序、音量、主题、是否显示沉浸页歌词、歌词字号、减少动效。

## 测试

| 范围 | 命令／方式 |
|---|---|
| Rust 全部单测 | `cargo test --workspace --locked`（覆盖链接解析、音源解析、媒体代理、队列状态机、存储迁移与恢复） |
| C++ 启动缓存测试 | `cmake --build build-musea --config Release --target musea_startup_cache_test`，然后运行构建目录中对应的可执行文件。测试使用本地样本 |
| C++ 更新检查测试 | 构建并运行 `musea_update_checker_test`，用本地 HTTP 响应覆盖版本比较、缺少安装包及请求错误 |
| QML 界面测试 | 设置 `QT_QUICK_CONTROLS_STYLE=Basic` 后运行 `qmltestrunner -input desktop/tests` |
| 离屏冒烟 | 使用带有离屏 Qt 插件的构建环境，设置 `QT_QPA_PLATFORM=offscreen` 后启动，检查 QML 加载 |

## 已知限制

- Windows 11 x64 和 Arch Linux x64（WSLg）已验证 Release 构建、CMake 安装及启动。Windows 的真实 B 站播放和扫码登录恢复，以及其他 Linux 发行版，仍待实测。
- Linux 归档包含 Qt 和 FFmpeg 运行库，运行时仍需要与构建环境兼容的系统库及图形、音频会话。
- 已知链接警告：Rust 静态库与 App 的 macOS 部署目标不一致时 `ld` 会提示版本差异，本机运行无碍，跨平台发布前需统一（见上文）。
- 节目音源依赖 B 站公开接口，接口或版权策略变动可能影响解析；遇到失败请先看播放栏给出的具体原因。
- 项目尚未附带自身开源许可证文件；对外分发前请补充 LICENSE 并确认字体 OFL 义务的履行。

## 相关文档

- [开发计划](PLAN.md)：实施顺序、阶段记录与已验证项（含历史目录与目标名，当前用法以本文为准）。
- [界面规格](docs/ui-spec.md) 与 `docs/prototype/`：界面设计依据。
