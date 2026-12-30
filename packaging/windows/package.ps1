#Requires -Version 7
<#
.SYNOPSIS
Builds dist/PortableShift-windows-x64.zip and, from the same files, the single
program dist/PortableShift-windows-x64-portable.exe.
.EXAMPLE
./packaging/windows/package.ps1 -FFmpegDir ffmpeg-dist
#>
param(
    [Parameter(Mandatory)][string]$FFmpegDir,
    [string]$OutDir = 'dist',
    # Package the programs already in this folder instead of building them.
    [string]$BinDir
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$ffmpeg = (Resolve-Path $FFmpegDir).Path
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Set-Location $root

# A static C runtime, so that no Visual C++ redistributable is needed. With
# --target the flag does not reach build scripts and procedural macros.
$target = 'x86_64-pc-windows-msvc'
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
$targetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
$built = Join-Path $targetRoot "$target/release"
if (-not $BinDir) {
    cargo build --release --target $target -p portableshift-gui -p portableshift-cli
    $BinDir = $built
}

$out = (New-Item -ItemType Directory -Force $OutDir).FullName
$stage = Join-Path $out 'stage'
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
$app = (New-Item -ItemType Directory -Force (Join-Path $stage 'PortableShift')).FullName
$bin = (New-Item -ItemType Directory -Force (Join-Path $app 'bin')).FullName
$licenses = (New-Item -ItemType Directory -Force (Join-Path $app 'LICENSES')).FullName

Copy-Item (Join-Path $BinDir 'PortableShift.exe'), (Join-Path $BinDir 'portableshift-cli.exe') $app
Copy-Item "$ffmpeg/bin/ffmpeg.exe", "$ffmpeg/bin/ffprobe.exe" $bin
Copy-Item README.md $app

$fonts = (New-Item -ItemType Directory -Force (Join-Path $app 'fonts')).FullName
# Fetched by packaging/fonts/fetch.sh.
Copy-Item vendor/fonts/*.ttc, vendor/fonts/*.otf $fonts
Copy-Item design/*.txt, design/NOTICE.md, vendor/fonts/NotoSansCJK-OFL.txt $licenses
Copy-Item "$ffmpeg/licenses/COPYING.GPLv3" (Join-Path $licenses 'FFmpeg-COPYING.GPLv3.txt')
Copy-Item "$ffmpeg/licenses/LICENSE.md" (Join-Path $licenses 'FFmpeg-LICENSE.md')
@(
    Get-Content "$ffmpeg/SOURCE.txt"
    ''
    & "$bin/ffmpeg.exe" -hide_banner -version
    ''
    & "$bin/ffmpeg.exe" -hide_banner -buildconf
) | Set-Content (Join-Path $licenses 'FFMPEG-BUILD.txt')

$zip = Join-Path $out 'PortableShift-windows-x64.zip'
Compress-Archive -Path $app -DestinationPath $zip -Force

$env:PORTABLESHIFT_PAYLOAD = $app
cargo build --release --target $target -p portableshift-portable
$env:PORTABLESHIFT_PAYLOAD = $null
$portable = Join-Path $out 'PortableShift-windows-x64-portable.exe'
Copy-Item (Join-Path $built 'PortableShift-portable.exe') $portable -Force
Get-Item $zip, $portable | Select-Object Name, Length
