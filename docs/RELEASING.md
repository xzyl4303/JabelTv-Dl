# Releasing JabelTV

This repository is prepared for GitHub source publication and Windows binary releases.

## Local Release Packaging

Recommended command:

```powershell
.\scripts\package-release.ps1 -DownloadFfmpeg
```

If you already have a Windows ffmpeg bundle, you can point the script at it:

```powershell
.\scripts\package-release.ps1 -FfmpegDir C:\path\to\ffmpeg\bin
```

The script will:

- run `cargo test --locked`
- build `jabeltv.exe` and `jabeltv-gui.exe` in release mode
- bundle `ffmpeg.exe` and `ffprobe.exe`
- create a Windows release ZIP
- create a source ZIP from the current working tree
- write `SHA256SUMS.txt`

Artifacts are written to `dist/`:

- `jabeltv-windows-x64-v<version>.zip`
- `jabeltv-source-v<version>.zip`
- `SHA256SUMS.txt`

## Bundled ffmpeg

The packaging script can download a Windows ffmpeg bundle from:

- `https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip`

License and notice files from that bundle are copied into the release package when present.

## GitHub Actions

The repository includes `.github/workflows/release-windows.yml`.

It runs on:

- `workflow_dispatch`
- pushes of tags matching `v*`

The workflow:

- builds the release package on `windows-latest`
- downloads ffmpeg automatically
- uploads the generated ZIP files as workflow artifacts
- attaches the ZIP files and checksums to the GitHub release for tagged builds

## Release Checklist

1. Update `Cargo.toml` version if needed.
2. Run `.\scripts\package-release.ps1 -DownloadFfmpeg`.
3. Verify the GUI starts from the unpacked ZIP.
4. Verify `jabeltv.exe --help` works from the unpacked ZIP.
5. Tag the release as `v<version>` and push the tag.
6. Confirm the GitHub release contains both ZIP files and `SHA256SUMS.txt`.
