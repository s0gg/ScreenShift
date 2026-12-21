#Requires -Version 7.4
# Compiles the installer from a directory containing the files to install.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string] $Version,
    [Parameter(Mandatory)][string] $AppDir,
    [Parameter(Mandatory)][string] $OutputDir
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
if (-not (Test-Path $iscc)) {
    throw "Inno Setup 6 is required (https://jrsoftware.org/isinfo.php). Not found: $iscc"
}
$AppDir = (Resolve-Path $AppDir).Path
$OutputDir = (New-Item $OutputDir -ItemType Directory -Force).FullName
& $iscc /Qp "/DAppVersion=$Version" "/DAppDir=$AppDir" "/O$OutputDir" "$PSScriptRoot\screenshift.iss"
