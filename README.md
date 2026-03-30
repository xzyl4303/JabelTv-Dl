![logo](logo.png)

# JabelTV Downloader

JabelTV is a Rust-based Jable downloader with two frontends:

- `jabeltv`: command-line interface
- `jabeltv-gui`: desktop GUI built with `iced`

The CLI and GUI share the same downloader core, including playlist extraction, concurrent HLS segment download, AES-128 decryption, merging, retry handling, and ffmpeg post-processing.

## Features

- Build the target page URL from a video code
- Extract the `.m3u8` playlist reference from page HTML
- Resolve variant playlists and choose the highest-bandwidth stream
- Download `.ts` segments concurrently
- Decrypt AES-128 HLS segments when required
- Merge segments and produce `.mp4` through `ffmpeg`
- Process multiple video codes concurrently
- Use website titles for task names and output filenames
- Manage current tasks in a dedicated list view
- Persist download history with requeue and selective cleanup
- Show in-app notifications when tasks finish or fail

## GUI Overview

The desktop app includes:

- collapsible left navigation with SVG icons
- white-first responsive layout
- download page for batch code input
- list page for current tasks, progress, search, filtering, and batch actions
- history page with selective cleanup, directory opening, and re-download shortcuts
- activity page for recent events and failures
- settings page for output path, concurrency, retries, timeouts, codecs, and notifications

Settings and history are stored in the user config directory:

```text
<config-dir>/jabeltv/desktop-settings.toml
<config-dir>/jabeltv/desktop-history.toml
```

## Build From Source

Requirements:

- Rust 1.85+
- Windows is the primary supported desktop target
- `ffmpeg` available in `PATH`, or configured in the app

Build:

```bash
cargo build --release --bin jabeltv --bin jabeltv-gui
```

Run:

```bash
cargo run --bin jabeltv-gui
cargo run --bin jabeltv -- abp-123
```

## Windows Release Package

The publishable Windows package is designed to contain:

```text
jabeltv-gui.exe
jabeltv.exe
ffmpeg.exe
ffprobe.exe
README.md
LICENSE
logo.png
THIRD_PARTY_NOTICES.txt
```

When `ffmpeg.exe` is placed next to the application binaries, the downloader will prefer that bundled copy automatically. This allows the GitHub release ZIP to run without requiring a separate ffmpeg installation.

## Packaging For GitHub Releases

Local packaging script:

```powershell
.\scripts\package-release.ps1 -DownloadFfmpeg
```

Outputs:

- `dist/jabeltv-windows-x64-v<version>.zip`
- `dist/jabeltv-source-v<version>.zip`
- `dist/SHA256SUMS.txt`

The source ZIP is created from the current working tree and excludes local build/output artifacts such as `target/`, `dist/`, and temporary download files.

GitHub Actions workflow:

- `.github/workflows/release-windows.yml`
- triggers on `workflow_dispatch` and `v*` tags
- builds release binaries
- downloads a Windows ffmpeg bundle
- creates the Windows ZIP and source ZIP
- uploads release assets and checksums

Detailed release steps are documented in [docs/RELEASING.md](docs/RELEASING.md).

## CLI Examples

Single code:

```bash
cargo run --bin jabeltv --release -- abp-123
```

Multiple codes:

```bash
cargo run --bin jabeltv --release -- abp-123 ipx-555 midv-901
```

Custom concurrency:

```bash
cargo run --bin jabeltv --release -- abp-123 ipx-555 --video-concurrency 2 --segment-concurrency 24
```

Example transcode:

```bash
cargo run --bin jabeltv --release -- abp-123 --video-codec h264_nvenc --audio-codec aac --video-bitrate 12M
```

## Validation

Verified locally:

```bash
cargo check --bin jabeltv-gui
cargo test
cargo build --bin jabeltv-gui
```

## Known Limitations

- The extractor still relies on fetching page HTML and locating an `.m3u8` reference.
- If the target site switches to a stronger dynamic-signing or script-generated delivery flow, extraction will need more work.
- The GitHub release package is currently planned for Windows x64 only.
