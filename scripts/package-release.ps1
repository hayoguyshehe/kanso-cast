$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
. "$PSScriptRoot\env.ps1"

$version = '2.3.0'
$distRoot = Join-Path $root 'dist'
$stageDir = Join-Path $distRoot "KansoCast-v$version-win64"
$zipPath = Join-Path $distRoot "KansoCast-v$version-win64-portable.zip"
$sumsPath = Join-Path $distRoot 'SHA256SUMS.txt'

Write-Host "1/5 Checking running processes & building KansoCast v$version (GPUI native release)..."
Get-Process -Name 'kansocast' -ErrorAction SilentlyContinue | Stop-Process -Force
$buildArgs = @('build', '--release', '--manifest-path', (Join-Path $root 'Cargo.toml'), '-p', 'kansocast')
if (-not $env:CI) {
    $buildArgs += @('-j', '2')
}
cargo @buildArgs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$exeSrc = Join-Path $root 'target\release\kansocast.exe'
if (-not (Test-Path $exeSrc)) {
    throw "Release binary not found at $exeSrc"
}

Write-Host '2/5 Staging distribution layout (with compressed broadcast-overlays.zip)...'
if (Test-Path $stageDir) {
    Remove-Item -Recurse -Force $stageDir
}
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $stageDir 'runtime') | Out-Null

Copy-Item $exeSrc (Join-Path $stageDir 'kansocast.exe')
Copy-Item -Recurse (Join-Path $root 'plugins') (Join-Path $stageDir 'plugins')
$tplSrc = Join-Path $root 'templates\broadcast-overlays'
if (Test-Path $tplSrc) {
    $tplStageDir = Join-Path $stageDir 'templates'
    New-Item -ItemType Directory -Force -Path $tplStageDir | Out-Null
    $tplZip = Join-Path $tplStageDir 'broadcast-overlays.zip'
    Compress-Archive -Path "$tplSrc\*" -DestinationPath $tplZip -CompressionLevel Optimal
}
foreach ($doc in @('README.md', 'CHANGELOG.md', 'LICENSE', 'SECURITY.md', 'CODE_SIGNING_POLICY.md', 'THIRD_PARTY_NOTICES.md', 'ARCHITECTURE.md', 'PLUGIN_SDK.md')) {
    $p = Join-Path $root $doc
    if (Test-Path $p) {
        Copy-Item $p (Join-Path $stageDir $doc)
    }
}

Write-Host '3/5 Bundling zero-dependency FFmpeg Essentials runtime (ffprobe excluded)...'
$ffmpegSrc = if ($env:KANSO_FFMPEG_PATH -and (Test-Path $env:KANSO_FFMPEG_PATH)) {
    $env:KANSO_FFMPEG_PATH
} else {
    & (Join-Path $PSScriptRoot 'fetch-win-ffmpeg.ps1') -Quiet | Select-Object -Last 1
}
if ($ffmpegSrc -and (Test-Path $ffmpegSrc)) {
    Copy-Item $ffmpegSrc (Join-Path $stageDir 'runtime\ffmpeg.exe')
    $srcParent = Split-Path -Parent $ffmpegSrc
    foreach ($meta in @('FFMPEG_LICENSE.txt', 'FFMPEG_README.txt')) {
        $metaPath = Join-Path $srcParent $meta
        if (Test-Path $metaPath) {
            Copy-Item $metaPath (Join-Path $stageDir "runtime\$meta")
        }
    }
} else {
    Write-Warning 'FFmpeg binary not found via KANSO_FFMPEG_PATH or fetch-win-ffmpeg.ps1; end-user will rely on system PATH.'
}

if ($env:KANSO_SIGN_PFX -and (Test-Path $env:KANSO_SIGN_PFX)) {
    $signtool = Get-Command signtool -ErrorAction SilentlyContinue
    if ($signtool) {
        Write-Host 'Signing binary with Authenticode certificate...'
        & $signtool.Source sign /f $env:KANSO_SIGN_PFX /p $env:KANSO_SIGN_PASSWORD /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 (Join-Path $stageDir 'kansocast.exe')
    }
}

$nsis = Get-Command makensis -ErrorAction SilentlyContinue
if ($nsis) {
    Write-Host '4/5 Building NSIS Windows Installer (LZMA Solid)...'
    & $nsis.Source (Join-Path $root 'installer\kansocast.nsi')
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} else {
    Write-Host '4/5 makensis not installed; skipping NSIS .exe installer (installer\kansocast.nsi ready for CI).'
}

Write-Host '5/5 Creating Portable ZIP and SHA256SUMS.txt...'
if (Test-Path $zipPath) {
    Remove-Item -Force $zipPath
}
Compress-Archive -Path "$stageDir\*" -DestinationPath $zipPath -CompressionLevel Optimal

$hashEntries = @()
foreach ($artifact in Get-ChildItem -Path $distRoot -File | Where-Object { $_.Extension -in '.zip', '.exe' }) {
    $h = (Get-FileHash -Path $artifact.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $hashEntries += "$h  $($artifact.Name)"
}
$exeHash = (Get-FileHash -Path (Join-Path $stageDir 'kansocast.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
$hashEntries += "$exeHash  KansoCast-v$version-win64/kansocast.exe"
$hashEntries | Set-Content -Path $sumsPath -Encoding UTF8

$unpackedBytes = (Get-ChildItem -Recurse -File $stageDir | Measure-Object -Property Length -Sum).Sum
$exeMb = [math]::Round((Get-Item (Join-Path $stageDir 'kansocast.exe')).Length / 1MB, 2)
$ffmpegMb = if (Test-Path (Join-Path $stageDir 'runtime\ffmpeg.exe')) {
    [math]::Round((Get-Item (Join-Path $stageDir 'runtime\ffmpeg.exe')).Length / 1MB, 2)
} else { 0 }
$tplMb = if (Test-Path (Join-Path $stageDir 'templates\broadcast-overlays.zip')) {
    [math]::Round((Get-Item (Join-Path $stageDir 'templates\broadcast-overlays.zip')).Length / 1MB, 2)
} else { 0 }
$zipMb = [math]::Round((Get-Item $zipPath).Length / 1MB, 2)
$unpackedMb = [math]::Round($unpackedBytes / 1MB, 2)

Write-Host "Packaged cleanly -> $zipPath"
Write-Host "Size Report: kansocast.exe=${exeMb} MB | runtime/ffmpeg.exe=${ffmpegMb} MB | templates.zip=${tplMb} MB | Unpacked=${unpackedMb} MB | Portable ZIP=${zipMb} MB"
$setupExe = Join-Path $distRoot "KansoCast-v$version-win64-setup.exe"
if (Test-Path $setupExe) {
    $setupMb = [math]::Round((Get-Item $setupExe).Length / 1MB, 2)
    Write-Host "NSIS Setup EXE: ${setupMb} MB ($setupExe)"
}
Get-Content $sumsPath
