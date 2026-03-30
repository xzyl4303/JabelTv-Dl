[CmdletBinding()]
param(
    [string]$Version,
    [string]$FfmpegDir,
    [string]$FfmpegUrl = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
    [switch]$DownloadFfmpeg,
    [switch]$SkipTests
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$CargoTomlPath = Join-Path $RepoRoot "Cargo.toml"
$DistDir = Join-Path $RepoRoot "dist"
$CacheDir = Join-Path $RepoRoot ".release-cache"
$StageDir = Join-Path $DistDir "_stage"
$ReleaseDir = Join-Path $RepoRoot "target\release"

$ExcludedSourcePrefixes = @(
    ".git",
    "target",
    "dist",
    ".release-cache",
    "__out",
    "__out_fix_test",
    "__out_repro",
    "dass-880"
)

$ExcludedSourceFiles = @(
    "download.py",
    "download_multiple_order.py",
    "requirement.txt",
    "__jable_page.html",
    "__playlist.m3u8",
    "__playlist_raw.m3u8",
    "__req_headers.rs",
    "__seg_test.ts"
)

function Get-CargoPackageVersion {
    param([string]$Path)

    $raw = Get-Content -LiteralPath $Path -Raw
    $match = [regex]::Match($raw, '(?m)^version\s*=\s*"([^"]+)"')
    if (-not $match.Success) {
        throw "Unable to read package version from Cargo.toml."
    }

    return $match.Groups[1].Value
}

function Normalize-VersionLabel {
    param(
        [string]$Candidate,
        [string]$Fallback
    )

    $value = if ([string]::IsNullOrWhiteSpace($Candidate)) {
        $Fallback
    } else {
        $Candidate.Trim()
    }

    if ($value.StartsWith("refs/tags/")) {
        $value = $value.Substring("refs/tags/".Length)
    }

    if (-not $value.StartsWith("v")) {
        $value = "v$value"
    }

    return $value
}

function Ensure-Directory {
    param([string]$Path)
    New-Item -ItemType Directory -Path $Path -Force | Out-Null
}

function Remove-PathIfExists {
    param([string]$Path)
    if (Test-Path -LiteralPath $Path) {
        Remove-Item -LiteralPath $Path -Force -Recurse
    }
}

function Resolve-ToolPath {
    param(
        [string]$BaseDir,
        [string]$FileName
    )

    $candidates = @(
        (Join-Path $BaseDir $FileName),
        (Join-Path $BaseDir ("bin\" + $FileName))
    )

    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }

    return $null
}

function Find-LicenseFiles {
    param([string]$Root)

    if (-not $Root -or -not (Test-Path -LiteralPath $Root)) {
        return @()
    }

    return @(
        Get-ChildItem -LiteralPath $Root -Recurse -File -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -match '^(LICENSE|COPYING|README)(\..+)?$' } |
            Select-Object -ExpandProperty FullName
    )
}

function Resolve-FfmpegBundle {
    param(
        [string]$ExplicitDir,
        [switch]$AllowDownload,
        [string]$DownloadUrl
    )

    if (-not [string]::IsNullOrWhiteSpace($ExplicitDir)) {
        $ffmpegPath = Resolve-ToolPath -BaseDir $ExplicitDir -FileName "ffmpeg.exe"
        if (-not $ffmpegPath) {
            throw "Could not find ffmpeg.exe in $ExplicitDir."
        }

        $ffprobePath = Resolve-ToolPath -BaseDir $ExplicitDir -FileName "ffprobe.exe"
        $licenseRoot = Split-Path -Parent $ffmpegPath
        if ((Split-Path $licenseRoot -Leaf) -ieq "bin") {
            $licenseRoot = Split-Path -Parent $licenseRoot
        }

        return [pscustomobject]@{
            FfmpegPath = $ffmpegPath
            FfprobePath = $ffprobePath
            LicenseFiles = @(Find-LicenseFiles -Root $licenseRoot)
        }
    }

    $ffmpegCommand = Get-Command ffmpeg.exe -ErrorAction SilentlyContinue
    if ($ffmpegCommand) {
        $ffprobeCommand = Get-Command ffprobe.exe -ErrorAction SilentlyContinue
        return [pscustomobject]@{
            FfmpegPath = $ffmpegCommand.Source
            FfprobePath = if ($ffprobeCommand) { $ffprobeCommand.Source } else { $null }
            LicenseFiles = @()
        }
    }

    if (-not $AllowDownload) {
        throw "ffmpeg.exe was not found. Use -FfmpegDir or -DownloadFfmpeg."
    }

    Ensure-Directory -Path $CacheDir
    $zipPath = Join-Path $CacheDir "ffmpeg-release-essentials.zip"
    $extractRoot = Join-Path $CacheDir "ffmpeg"
    Remove-PathIfExists -Path $extractRoot

    Invoke-WebRequest -Uri $DownloadUrl -OutFile $zipPath
    Expand-Archive -LiteralPath $zipPath -DestinationPath $extractRoot -Force

    $ffmpegPath = Get-ChildItem -LiteralPath $extractRoot -Recurse -File -Filter "ffmpeg.exe" |
        Select-Object -First 1 -ExpandProperty FullName
    if (-not $ffmpegPath) {
        throw "Downloaded ffmpeg archive did not contain ffmpeg.exe."
    }

    $ffprobePath = Get-ChildItem -LiteralPath $extractRoot -Recurse -File -Filter "ffprobe.exe" |
        Select-Object -First 1 -ExpandProperty FullName
    $licenseRoot = Split-Path -Parent $ffmpegPath
    if ((Split-Path $licenseRoot -Leaf) -ieq "bin") {
        $licenseRoot = Split-Path -Parent $licenseRoot
    }

    return [pscustomobject]@{
        FfmpegPath = $ffmpegPath
        FfprobePath = $ffprobePath
        LicenseFiles = @(Find-LicenseFiles -Root $licenseRoot)
    }
}

function New-ZipFromDirectory {
    param(
        [string]$SourceDir,
        [string]$DestinationZip
    )

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    if (Test-Path -LiteralPath $DestinationZip) {
        Remove-Item -LiteralPath $DestinationZip -Force
    }

    [System.IO.Compression.ZipFile]::CreateFromDirectory(
        $SourceDir,
        $DestinationZip,
        [System.IO.Compression.CompressionLevel]::Optimal,
        $true
    )
}

function Should-ExcludeSourcePath {
    param([string]$RelativePath)

    if ([string]::IsNullOrWhiteSpace($RelativePath)) {
        return $false
    }

    $normalized = $RelativePath.Replace("\", "/")
    $fileName = Split-Path $normalized -Leaf

    if ($ExcludedSourceFiles -contains $fileName) {
        return $true
    }

    foreach ($prefix in $ExcludedSourcePrefixes) {
        if ($normalized -eq $prefix -or $normalized.StartsWith("$prefix/")) {
            return $true
        }
    }

    return $false
}

function Copy-SourceTree {
    param(
        [string]$SourceRoot,
        [string]$DestinationRoot,
        [string]$RelativePath = ""
    )

    $currentSource = if ([string]::IsNullOrEmpty($RelativePath)) {
        $SourceRoot
    } else {
        Join-Path $SourceRoot $RelativePath
    }

    foreach ($item in Get-ChildItem -LiteralPath $currentSource -Force) {
        $childRelative = if ([string]::IsNullOrEmpty($RelativePath)) {
            $item.Name
        } else {
            Join-Path $RelativePath $item.Name
        }

        if (Should-ExcludeSourcePath -RelativePath $childRelative) {
            continue
        }

        $destinationPath = Join-Path $DestinationRoot $childRelative
        if ($item.PSIsContainer) {
            Ensure-Directory -Path $destinationPath
            Copy-SourceTree -SourceRoot $SourceRoot -DestinationRoot $DestinationRoot -RelativePath $childRelative
            continue
        }

        $destinationParent = Split-Path -Parent $destinationPath
        Ensure-Directory -Path $destinationParent
        Copy-Item -LiteralPath $item.FullName -Destination $destinationPath -Force
    }
}

function Write-ThirdPartyNotices {
    param(
        [string]$PackageRoot,
        [string[]]$LicenseFiles,
        [string]$DownloadUrl
    )

    $noticePath = Join-Path $PackageRoot "THIRD_PARTY_NOTICES.txt"
    @(
        "This package bundles ffmpeg binaries for convenience.",
        "",
        "Packaging source:",
        $DownloadUrl,
        "",
        "Upstream project:",
        "https://ffmpeg.org/",
        "",
        "License and notice files copied from the ffmpeg bundle, when present, are stored in third_party\ffmpeg."
    ) | Set-Content -LiteralPath $noticePath

    if ($LicenseFiles.Count -eq 0) {
        return
    }

    $licenseDir = Join-Path $PackageRoot "third_party\ffmpeg"
    Ensure-Directory -Path $licenseDir

    foreach ($licenseFile in $LicenseFiles) {
        Copy-Item -LiteralPath $licenseFile -Destination (Join-Path $licenseDir (Split-Path $licenseFile -Leaf)) -Force
    }
}

$cargoVersion = Get-CargoPackageVersion -Path $CargoTomlPath
$versionLabel = Normalize-VersionLabel -Candidate $Version -Fallback $cargoVersion
$binaryPackageName = "jabeltv-windows-x64-$versionLabel"
$sourcePackageName = "jabeltv-source-$versionLabel"
$binaryStageDir = Join-Path $StageDir $binaryPackageName
$sourceStageDir = Join-Path $StageDir $sourcePackageName
$binaryZipPath = Join-Path $DistDir "$binaryPackageName.zip"
$sourceZipPath = Join-Path $DistDir "$sourcePackageName.zip"
$checksumPath = Join-Path $DistDir "SHA256SUMS.txt"

Ensure-Directory -Path $DistDir
Remove-PathIfExists -Path $StageDir
Ensure-Directory -Path $StageDir

if (-not $SkipTests) {
    & cargo test --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo test failed."
    }
}

& cargo build --release --locked --bin jabeltv --bin jabeltv-gui
if ($LASTEXITCODE -ne 0) {
    throw "cargo build --release failed."
}

$ffmpegBundle = Resolve-FfmpegBundle -ExplicitDir $FfmpegDir -AllowDownload:$DownloadFfmpeg -DownloadUrl $FfmpegUrl

Ensure-Directory -Path $binaryStageDir
Copy-Item -LiteralPath (Join-Path $ReleaseDir "jabeltv.exe") -Destination (Join-Path $binaryStageDir "jabeltv.exe") -Force
Copy-Item -LiteralPath (Join-Path $ReleaseDir "jabeltv-gui.exe") -Destination (Join-Path $binaryStageDir "jabeltv-gui.exe") -Force
Copy-Item -LiteralPath (Join-Path $RepoRoot "README.md") -Destination (Join-Path $binaryStageDir "README.md") -Force
Copy-Item -LiteralPath (Join-Path $RepoRoot "LICENSE") -Destination (Join-Path $binaryStageDir "LICENSE") -Force
Copy-Item -LiteralPath (Join-Path $RepoRoot "logo.png") -Destination (Join-Path $binaryStageDir "logo.png") -Force
Copy-Item -LiteralPath $ffmpegBundle.FfmpegPath -Destination (Join-Path $binaryStageDir "ffmpeg.exe") -Force
if ($ffmpegBundle.FfprobePath) {
    Copy-Item -LiteralPath $ffmpegBundle.FfprobePath -Destination (Join-Path $binaryStageDir "ffprobe.exe") -Force
}
Write-ThirdPartyNotices -PackageRoot $binaryStageDir -LicenseFiles $ffmpegBundle.LicenseFiles -DownloadUrl $FfmpegUrl

Copy-SourceTree -SourceRoot $RepoRoot -DestinationRoot $sourceStageDir

New-ZipFromDirectory -SourceDir $binaryStageDir -DestinationZip $binaryZipPath
New-ZipFromDirectory -SourceDir $sourceStageDir -DestinationZip $sourceZipPath

$hashLines = @()
foreach ($file in @($binaryZipPath, $sourceZipPath)) {
    $hash = Get-FileHash -LiteralPath $file -Algorithm SHA256
    $hashLines += ("{0}  {1}" -f $hash.Hash.ToLowerInvariant(), (Split-Path $file -Leaf))
}
$hashLines | Set-Content -LiteralPath $checksumPath

Remove-PathIfExists -Path $StageDir

Write-Host "Created release artifacts:"
Write-Host "  $binaryZipPath"
Write-Host "  $sourceZipPath"
Write-Host "  $checksumPath"
