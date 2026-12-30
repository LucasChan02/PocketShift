#Requires -Version 7
<#
.SYNOPSIS
Builds dist/PortableShift-windows-x64-setup.exe with Inno Setup from the folder
that package.ps1 staged. Installs Inno Setup with Chocolatey if it is missing.
#>
param([string]$OutDir = 'dist')
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Set-Location $root
$out = (Resolve-Path $OutDir).Path
$source = Join-Path $out 'stage/PortableShift'
if (-not (Test-Path $source)) { throw "Run package.ps1 first: $source is missing." }

function Find-Iscc {
    $command = Get-Command iscc -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    Get-ChildItem "${env:ProgramFiles(x86)}\Inno Setup*\ISCC.exe", "$env:ProgramFiles\Inno Setup*\ISCC.exe" `
        -ErrorAction SilentlyContinue | Select-Object -Last 1 -ExpandProperty FullName
}

$iscc = Find-Iscc
if (-not $iscc) {
    choco install innosetup --yes --no-progress
    $iscc = Find-Iscc
}
if (-not $iscc) { throw 'Inno Setup was not found.' }

$match = Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1
if (-not $match) { throw 'No version in Cargo.toml.' }
$version = $match.Matches[0].Groups[1].Value

& $iscc "/DAppVersion=$version" "/DSourceDir=$source" "/DOutputDir=$out" `
    "/DIconFile=$root\packaging\icons\portableshift.ico" "$PSScriptRoot\installer.iss"
