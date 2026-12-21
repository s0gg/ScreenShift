#Requires -Version 7.4
# Builds everything that is published in a release. Requires cargo-about and Inno Setup 6.
#
#   dist/      the installer and the portable archive
#   dist-app/  the files they contain
[CmdletBinding()]
param([Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string] $Version)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Split-Path $PSScriptRoot)

foreach ($directory in 'dist', 'dist-app') {
    if (Test-Path $directory) { Remove-Item $directory -Recurse }
    $null = New-Item $directory -ItemType Directory
}

$env:SCREENSHIFT_VERSION = $Version
cargo build --release --locked --bins
Copy-Item target/release/screenshift.exe, target/release/screenshift-tray.exe dist-app
Copy-Item LICENSE-MIT, LICENSE-APACHE dist-app
cargo about generate --locked --fail --output-file dist-app/THIRD-PARTY-LICENSES.txt installer/licenses.hbs
cargo run --quiet --locked --example icon -- dist-app/screenshift.ico

foreach ($exe in Get-ChildItem dist-app/*.exe) {
    $content = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($exe))
    if ($content -match 'VCRUNTIME\d+') {
        throw "$($exe.Name) depends on the Visual C++ Redistributable, which may not be installed"
    }
}

./installer/build.ps1 -Version $Version -AppDir dist-app -OutputDir dist
Get-ChildItem dist-app | Where-Object Extension -NE '.ico' | Compress-Archive -DestinationPath dist/ScreenShift-Portable-x64.zip
Get-ChildItem dist
