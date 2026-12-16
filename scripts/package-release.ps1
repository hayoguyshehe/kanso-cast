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

Write-Host '2/5 Staging distribution layout...'
if (Test-Path $stageDir) {
    Remove-Item -Recurse -Force $stageDir
}
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $stageDir 'runtime') | Out-Null

Copy-Item $exeSrc (Join-Path $stageDir 'kansocast.exe')
Copy-Item -Recurse (Join-Path $root 'plugins') (Join-Path $stageDir 'plugins')
if (Test-Path (Join-Path $root 'templates')) {
    Copy-Item -Recurse (Join-Path $root 'templates') (Join-Path $stageDir 'templates')
}
foreach ($doc in @('README.md', 'CHANGELOG.md', 'LICENSE', 'SECURITY.md', 'CODE_SIGNING_POLICY.md', 'THIRD_PARTY_NOTICES.md', 'ARCHITECTURE.md', 'PLUGIN_SDK.md')) {
    $p = Join-Path $root $doc
    if (Test-Path $p) {
        Copy-Item $p (Join-Path $stageDir $doc)
    }
}

Write-Host '3/5 Bundling zero-dependency FFmpeg/FFprobe runtime...'
$chocoFfmpeg = Get-ChildItem -Path 'C:\ProgramData\chocolatey\lib\ffmpeg*\tools\ffmpeg\bin\ffmpeg.exe' -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
$ffmpegCmd = Get-Command ffmpeg -ErrorAction SilentlyContinue
$ffmpegSrc = if ($env:KANSO_FFMPEG_PATH -and (Test-Path $env:KANSO_FFMPEG_PATH)) {
    $env:KANSO_FFMPEG_PATH
} elseif ($chocoFfmpeg -and (Test-Path $chocoFfmpeg)) {
    $chocoFfmpeg
} elseif ($ffmpegCmd) {
    $ffmpegCmd.Source
} else {
    $null
}
if ($ffmpegSrc -and (Test-Path $ffmpegSrc)) {
    Copy-Item $ffmpegSrc (Join-Path $stageDir 'runtime\ffmpeg.exe')
    $ffprobeSrc = Join-Path (Split-Path -Parent $ffmpegSrc) 'ffprobe.exe'
    if (Test-Path $ffprobeSrc) {
        Copy-Item $ffprobeSrc (Join-Path $stageDir 'runtime\ffprobe.exe')
    }
} else {
    Write-Warning 'FFmpeg binary not found via KANSO_FFMPEG_PATH or PATH; end-user will rely on system PATH.'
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
    Write-Host '4/5 Building NSIS Windows Installer...'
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

Write-Host "Packaged cleanly -> $zipPath"
Get-Content $sumsPath
