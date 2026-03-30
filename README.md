
# JabelTV Downloader

一个基于 Rust 的 Jable 下载器，提供两套前端：

- `jabeltv`：命令行版本
- `jabeltv-gui`：桌面 GUI 版本

CLI 和 GUI 共享同一套下载核心，支持页面抓取、播放列表解析、分片并发下载、AES-128 解密、分片合并和 `ffmpeg` 后处理。

## AI 声明

本项目声明为一个“全部由 AI 构成”的工程实践仓库。

仓库中的需求整理、方案设计、Rust 核心实现、桌面界面组织、发布脚本、说明文档与迭代性重构，均以 AI 生成为主；人工主要负责提出目标、提供约束、验证结果、决定取舍，以及对最终产物负责。

换句话说，这不是“人工写完后再让 AI 润色”的项目，而是一个从原型到工程化都以 AI 为核心生产方式完成的项目。

## 项目由来

这个项目最早来自一个很直接的需求：把 Jable 相关下载流程做成一个可重复使用、可批量处理、可桌面化操作的工具。

仓库中早期保留过一版 Python 原型脚本，它的价值主要在于验证以下事情是否可行：

- 目标页面是否能稳定抓到 HTML
- HTML 中是否能提取出有效的 `.m3u8`
- HLS 分片是否能批量下载和合并
- 加密分片是否能正确解密

原型验证通过后，项目逐步转向 Rust，原因也很明确：

- 需要更稳定的并发模型
- 需要更清晰的核心库与前端分层
- 需要一个更容易发布给 Windows 用户的桌面版本
- 需要把“脚本能跑”升级成“项目可编译、可打包、可发布、可维护”

因此，当前仓库的主线实现已经不再是旧 Python 脚本，而是完整的 Rust CLI + Rust GUI 工程。

## 开发过程

这个仓库大致经历了下面几个阶段：

1. Python 原型阶段  
   先验证页面抓取、播放列表定位、分片下载、合并逻辑是否成立。

2. Rust 核心阶段  
   将下载流程抽象为共享库，统一配置结构、进度事件、错误处理和任务执行逻辑。

3. CLI 工具阶段  
   增加命令行入口，支持单个或多个番号批量处理，方便测试与自动化调用。

4. GUI 桌面阶段  
   使用 `iced` 构建桌面界面，加入任务列表、历史记录、活动日志、设置页和通知能力。

5. 发布工程化阶段  
   增加 Windows 打包脚本、源码包生成逻辑、GitHub Actions 工作流，以及发布说明文档。

从结果上看，这个项目不只是“一个下载脚本”，而是一个带有共享核心、双前端和发布能力的完整仓库。

## 功能概览

- 根据番号自动拼接目标页面 URL
- 从页面 HTML 中提取 `.m3u8` 播放列表
- 解析主播放列表并自动选择最高码率变体
- 并发下载 `.ts` 分片
- 支持 AES-128 HLS 分片解密
- 合并分片并交给 `ffmpeg` 输出为 `.mp4`
- 支持批量任务
- 使用网页标题作为任务标题和输出文件名
- GUI 中支持任务列表、筛选、搜索、重试、继续下载和删除
- 保存历史记录与桌面设置
- 支持在应用目录旁优先使用随包分发的 `ffmpeg.exe`

## 下载流程

当前主线逻辑可以概括为：

1. 输入番号
2. 根据模板构造页面 URL
3. 抓取页面 HTML
4. 提取 `.m3u8` 地址
5. 如果是主播放列表，则选择最高带宽变体
6. 解析媒体分片列表
7. 并发下载 `.ts` 分片
8. 如有 AES-128 加密，则按 key + IV 解密
9. 将分片顺序合并为中间 `.ts`
10. 调用 `ffmpeg` 生成最终 `.mp4`

## 代码架构

### 核心文件

| 路径 | 作用 |
| --- | --- |
| `src/lib.rs` | 下载核心库。负责配置、页面抓取、`.m3u8` 提取、主/子播放列表解析、分片并发下载、AES-128 解密、分片合并、`ffmpeg` 调用、取消控制和进度事件。 |
| `src/main.rs` | CLI 入口。负责命令行参数解析、标准输入交互、批量任务启动和命令行进度输出。 |
| `src/bin/jabeltv-gui.rs` | GUI 入口。负责桌面应用状态、页面切换、任务管理、后台工作线程、历史记录、设置持久化和界面渲染。 |
| `scripts/package-release.ps1` | Windows 发布打包脚本。可生成二进制包、源码包和校验文件。 |
| `docs/RELEASING.md` | 发布说明文档。 |
| `.github/workflows/release-windows.yml` | GitHub Actions 发布工作流。 |

### 分层思路

项目大致分成三层：

- 核心层：`src/lib.rs`
- 命令行层：`src/main.rs`
- 桌面层：`src/bin/jabeltv-gui.rs`

这种结构的优点是：

- 下载逻辑只写一份
- CLI 和 GUI 不会各自维护一套实现
- 后续如果要增加 Web API 或其他前端，也可以继续复用核心层

### 核心层内部职责

`src/lib.rs` 里承担了项目最关键的下载流水线，主要包括：

- `DownloaderConfig`：统一下载配置
- `ProgressEvent` / `VideoStage`：统一进度事件模型
- `run_batch` / `run_video`：批量任务和单任务执行入口
- HTML 抓取与标题提取
- `.m3u8` 地址定位
- 主播放列表和媒体播放列表解析
- 分片下载与重试
- AES-128 解密
- 分片合并
- `ffmpeg` 后处理
- Windows 下的请求回退逻辑

### GUI 层职责

桌面版本除了调用核心库以外，还负责：

- 下载任务列表展示
- 历史记录保存和重下
- 当前活动日志显示
- 设置页面持久化
- 取消、继续、重试等操作
- 输出目录与 `ffmpeg` 路径配置

当前设置与历史默认写入用户配置目录：

```text
<config-dir>/jabeltv/desktop-settings.toml
<config-dir>/jabeltv/desktop-history.toml
```

## 项目目录

```text
.
├─ .github/
│  └─ workflows/
│     └─ release-windows.yml
├─ docs/
│  └─ RELEASING.md
├─ scripts/
│  └─ package-release.ps1
├─ src/
│  ├─ bin/
│  │  └─ jabeltv-gui.rs
│  ├─ lib.rs
│  └─ main.rs
├─ Cargo.toml
├─ Cargo.lock
├─ LICENSE
└─ README.md
```

## 编译环境

建议环境：

- Rust `1.85+`
- Windows x64
- 已安装 `ffmpeg`，并确保其在 `PATH` 中

说明：

- 当前项目的主要桌面发布目标是 Windows
- CLI 理论上更容易跨平台，但 GUI 和打包流程当前以 Windows 为主
- 如果把 `ffmpeg.exe` 放到程序同目录，程序会优先使用随包版本

## 从源码编译

### 1. 检查工具链

```powershell
rustc --version
cargo --version
```

### 2. 拉取源码

```powershell
git clone <your-repo-url>
cd JabelTv
```

### 3. 进行检查

```powershell
cargo check
```

### 4. 编译 CLI 与 GUI

```powershell
cargo build --bin jabeltv --bin jabeltv-gui
```

### 5. 编译 Release 版本

```powershell
cargo build --release --bin jabeltv --bin jabeltv-gui
```

生成结果位于：

```text
target/debug/
target/release/
```

## 运行方法

### 启动 GUI

```powershell
cargo run --bin jabeltv-gui
```

### CLI 下载单个番号

```powershell
cargo run --bin jabeltv -- abp-123
```

### CLI 下载多个番号

```powershell
cargo run --bin jabeltv -- abp-123 ipx-555 midv-901
```

### 调整并发参数

```powershell
cargo run --bin jabeltv -- abp-123 ipx-555 --video-concurrency 2 --segment-concurrency 24
```

### 指定编码参数

```powershell
cargo run --bin jabeltv -- abp-123 --video-codec h264_nvenc --audio-codec aac --video-bitrate 12M
```

## 打包发布

项目已经包含本地 Windows 打包脚本：

```powershell
.\scripts\package-release.ps1 -DownloadFfmpeg
```

该脚本会：

- 运行测试
- 编译 `jabeltv.exe` 和 `jabeltv-gui.exe`
- 下载或收集 `ffmpeg.exe` / `ffprobe.exe`
- 生成 Windows 发布 ZIP
- 生成源码 ZIP
- 生成 `SHA256SUMS.txt`

默认输出到 `dist/`：

- `jabeltv-windows-x64-v<version>.zip`
- `jabeltv-source-v<version>.zip`
- `SHA256SUMS.txt`

源码包会排除：

- `target/`
- `dist/`
- 本地下载输出目录
- 调试残留文件
- 旧的 Python 原型脚本和相关残留文件

如果你准备把仓库上传到自己的 GitHub，这一套结构已经适合继续做 Release 工作流。

## GitHub Actions

仓库已包含：

- `.github/workflows/release-windows.yml`

工作流支持：

- `workflow_dispatch`
- `v*` 标签触发

它会在 Windows 环境下构建发布包，并上传产物。

## 已验证内容

当前仓库内已经围绕以下方向做过工程化处理：

- `cargo check`
- `cargo test`
- `cargo build --bin jabeltv-gui`
- Windows 发布脚本
- GitHub Release 工作流

## 已知限制

- 当前提取逻辑仍然依赖页面 HTML 中可定位的 `.m3u8`
- 如果目标站点切换为更强的动态签名或完全脚本化播放链路，提取逻辑需要继续调整
- 当前正式发布目标主要是 Windows x64

## 关于旧 Python 文件

仓库里如果还保留早期 Python 文件，它们只代表历史原型，不属于当前主线实现，也不应被视为当前项目架构的一部分。

当前主线工程应以 Rust 代码、发布脚本和文档为准。

## 许可协议

本项目使用 [MIT License](LICENSE)。

