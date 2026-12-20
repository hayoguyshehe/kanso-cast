param(
    [string]$DestDir = (Join-Path $env:USERPROFILE '.cache\kansocast\ffmpeg-9.1-win64-essentials'),
    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'

# Pinned official GyanD/codexffmpeg v9.1 Essentials release (SHA-256 verified)
$FfmpegVersion = '9.1'
$ArchiveUrl = 'https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip'
$ArchiveSha256 = 'b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd'

function Get-Sha256Hex([string]$Path) {
    return (Get-FileHash -Path $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Test-ValidCache([string]$Dir) {
    $ffmpeg = Join-Path $Dir 'ffmpeg.exe'
    $ffprobe = Join-Path $Dir 'ffprobe.exe'
    $shaFile = Join-Path $Dir 'ffmpeg.sha256'
    $lic = Join-Path $Dir 'FFMPEG_LICENSE.txt'
    $readme = Join-Path $Dir 'FFMPEG_README.txt'
    if (-not ((Test-Path $ffmpeg) -and (Test-Path $ffprobe) -and (Test-Path $shaFile) -and (Test-Path $lic) -and (Test-Path $readme))) {
        return $false
    }
    $expected = (Get-Content -Path $shaFile -Raw).Trim().ToLowerInvariant()
    if ([string]::IsNullOrWhiteSpace($expected)) {
        return $false
    }
    return (Get-Sha256Hex $ffmpeg) -eq $expected
}

New-Item -ItemType Directory -Force -Path $DestDir | Out-Null

if (Test-ValidCache $DestDir) {
    if (-not $Quiet) {
        Write-Host "Using verified cached Windows FFmpeg $FfmpegVersion Essentials in $DestDir"
    }
} else {
    $tmpRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("kanso_ffmpeg_" + [System.Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tmpRoot | Out-Null
    try {
        $zipFile = Join-Path $tmpRoot 'ffmpeg-essentials.zip'
        $extractDir = Join-Path $tmpRoot 'extracted'

        if (-not $Quiet) {
            Write-Host "Downloading pinned Windows FFmpeg $FfmpegVersion Essentials ($ArchiveUrl)..."
        }
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -Uri $ArchiveUrl -OutFile $zipFile -UseBasicParsing

        $actualSha = Get-Sha256Hex $zipFile
        if ($actualSha -ne $ArchiveSha256) {
            throw "SHA-256 mismatch for $ArchiveUrl (expected $ArchiveSha256, got $actualSha)"
        }

        Expand-Archive -Path $zipFile -DestinationPath $extractDir -Force

        $ffmpegFound = Get-ChildItem -Path $extractDir -Recurse -Filter 'ffmpeg.exe' | Select-Object -First 1
        $ffprobeFound = Get-ChildItem -Path $extractDir -Recurse -Filter 'ffprobe.exe' | Select-Object -First 1
        $licenseFound = Get-ChildItem -Path $extractDir -Recurse -Filter 'LICENSE' | Select-Object -First 1

        if (-not $ffmpegFound) {
            throw 'ffmpeg.exe not found inside extracted FFmpeg Essentials archive'
        }
        if (-not $ffprobeFound) {
            throw 'ffprobe.exe not found inside extracted FFmpeg Essentials archive'
        }

        $destFfmpeg = Join-Path $DestDir 'ffmpeg.exe'
        $destFfprobe = Join-Path $DestDir 'ffprobe.exe'
        $destSha = Join-Path $DestDir 'ffmpeg.sha256'
        $destLic = Join-Path $DestDir 'FFMPEG_LICENSE.txt'
        $destReadme = Join-Path $DestDir 'FFMPEG_README.txt'

        Copy-Item -Path $ffmpegFound.FullName -Destination $destFfmpeg -Force
        Copy-Item -Path $ffprobeFound.FullName -Destination $destFfprobe -Force
        if ($licenseFound) {
            Copy-Item -Path $licenseFound.FullName -Destination $destLic -Force
        } else {
            @(
                "FFmpeg $FfmpegVersion Essentials External Runtime",
                'See https://ffmpeg.org/download.html and https://www.gyan.dev/ffmpeg/builds/ for source & license.'
            ) | Set-Content -Path $destLic -Encoding UTF8
        }

        @(
            "FFmpeg $FfmpegVersion Essentials Runtime (Windows x64)"
            "======================================================"
            ""
            "KansoCast bundles an unmodified external ffmpeg.exe binary compiled from"
            "upstream FFmpeg $FfmpegVersion (invoked strictly over Windows Named Pipes)."
            ""
            "Source & Build Provenance:"
            "- Official upstream: https://ffmpeg.org"
            "- GyanD codexffmpeg $FfmpegVersion Essentials: $ArchiveUrl"
            "- Archive SHA-256: $ArchiveSha256"
            ""
            "Users may freely swap runtime/ffmpeg.exe with any custom FFmpeg build"
            "via PATH or KANSO_FFMPEG_PATH."
        ) | Set-Content -Path $destReadme -Encoding UTF8

        (Get-Sha256Hex $destFfmpeg) | Set-Content -Path $destSha -Encoding ASCII
    } finally {
        Remove-Item -Recurse -Force -Path $tmpRoot -ErrorAction SilentlyContinue
    }
}

$ffmpegExe = Join-Path $DestDir 'ffmpeg.exe'
$encText = (& $ffmpegExe -hide_banner -encoders | Out-String)
foreach ($reqEnc in @('libx264', 'h264_nvenc', 'h264_amf', 'h264_qsv')) {
    if ($encText -notmatch $reqEnc) {
        throw "FFmpeg Essentials binary missing required encoder '$reqEnc'"
    }
}

if (-not $Quiet) {
    $mb = [math]::Round((Get-Item $ffmpegExe).Length / 1MB, 2)
    Write-Host "Verified FFmpeg $FfmpegVersion Essentials ($mb MB): $ffmpegExe"
}

return $ffmpegExe
