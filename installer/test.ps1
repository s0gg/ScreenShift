#Requires -Version 7.4
# Installs an old version, updates it with the given installer, and uninstalls it again.
# This changes the current user's environment, so it refuses to run if ScreenShift is in use.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Installer,
    [Parameter(Mandatory)][string] $Version,
    # The files the installer was built from.
    [Parameter(Mandatory)][string] $AppDir
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{3F5D36AF-1983-431D-A617-CF8D3ACBCA71}_is1'
$installDir = Join-Path $env:LOCALAPPDATA 'Programs\ScreenShift'
$cli = Join-Path $installDir 'screenshift.exe'
$tray = Join-Path $installDir 'screenshift-tray.exe'
$startMenu = Join-Path ([Environment]::GetFolderPath('Programs')) 'ScreenShift.lnk'
$startup = Join-Path ([Environment]::GetFolderPath('Startup')) 'ScreenShift.lnk'
$work = Join-Path ([IO.Path]::GetTempPath()) "screenshift-installer-test-$PID"

function Assert([bool] $condition, [string] $message) {
    if (-not $condition) { throw "FAILED: $message" }
    Write-Host "ok: $message"
}

function Wait-Until([string] $what, [scriptblock] $condition) {
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    while (-not (& $condition)) {
        if ([DateTime]::UtcNow -gt $deadline) { throw "FAILED: timed out waiting for $what" }
        Start-Sleep -Milliseconds 100
    }
    Write-Host "ok: $what"
}

function Test-TrayRunning {
    $mutex = $null
    $running = [Threading.Mutex]::TryOpenExisting('ScreenShiftTray.SingleInstance', [ref] $mutex)
    if ($mutex) { $mutex.Dispose() }
    $running
}

# Start-Process -Wait would also wait for the tray app, which setup leaves running.
function Invoke-Setup([string] $path, [string] $log, [string[]] $options = @()) {
    $arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$work\$log`"") + $options
    $process = Start-Process $path -ArgumentList $arguments -PassThru
    $null = $process.Handle # Without this, the exit code is lost once the process has ended.
    if (-not $process.WaitForExit(120000)) {
        $process.Kill($true)
        throw "FAILED: $path did not finish"
    }
    Assert ($process.ExitCode -eq 0) "$log finished with exit code $($process.ExitCode)"
}

if ((Test-Path $uninstallKey) -or (Test-Path $installDir) -or (Test-TrayRunning)) {
    throw 'ScreenShift is installed or running on this machine. Uninstall it before running this test.'
}
$null = New-Item $work -ItemType Directory

try {
    Write-Host '--- Install an old version'
    $oldApp = Join-Path $work 'old-app'
    Copy-Item $AppDir $oldApp -Recurse
    Set-Content (Join-Path $oldApp 'screenshift.exe') 'placeholder for an old version'
    & "$PSScriptRoot\build.ps1" -Version 0.0.1 -AppDir $oldApp -OutputDir "$work\old"
    Invoke-Setup "$work\old\ScreenShift-Setup-x64.exe" 'install.log' '/TASKS=startup'
    Assert ((Get-ItemPropertyValue $uninstallKey DisplayVersion) -eq '0.0.1') 'the old version is registered'
    Assert (Test-Path $startMenu) 'the Start menu shortcut exists'
    Assert (Test-Path $startup) 'the startup shortcut exists'
    Assert (-not (Test-TrayRunning)) 'a silent installation does not start the app'

    Write-Host '--- Update while the app is running'
    $before = Start-Process $tray -PassThru
    Wait-Until 'the tray app is running' { Test-TrayRunning }
    Invoke-Setup $Installer 'update.log'
    Assert ($before.HasExited) 'the old process was closed'
    Wait-Until 'the tray app is running again' { Test-TrayRunning }
    $after = @(Get-Process screenshift-tray)
    Assert ($after.Count -eq 1 -and $after[0].Path -eq $tray) 'the installed tray app was restarted'
    Assert ((Get-ItemPropertyValue $uninstallKey DisplayVersion) -eq $Version) 'the new version is registered'
    Assert ((& $cli --version) -eq "screenshift $Version") 'the program files were replaced'
    Assert (Test-Path $startup) 'the update keeps the startup setting'
    & $cli list

    Write-Host '--- Uninstall while the app is running'
    Invoke-Setup (Join-Path $installDir 'unins000.exe') 'uninstall.log'
    # The uninstaller finishes in a second process after the first one has ended.
    Wait-Until 'the program files are gone' { -not (Test-Path $installDir) }
    Wait-Until 'the registration is gone' { -not (Test-Path $uninstallKey) }
    Assert (-not (Test-TrayRunning)) 'the tray app was closed'
    Assert (-not (Test-Path $startMenu)) 'the Start menu shortcut is gone'
    Assert (-not (Test-Path $startup)) 'the startup shortcut is gone'
    Write-Host 'All installer checks passed.'
}
catch {
    Get-ChildItem $work -Filter *.log | ForEach-Object {
        Write-Host "--- $($_.Name)"
        Get-Content $_ | Write-Host
    }
    throw
}
finally {
    Get-Process screenshift-tray -ErrorAction Ignore | Where-Object Path -EQ $tray | Stop-Process
    Remove-Item $work -Recurse -Force -ErrorAction Ignore
}
