# Install corsair-tray for the current user and start it. Safe to run again to
# update. Run it from a normal terminal: started from a packaged app (MSIX),
# Windows keeps the files and the Run value private to that app.
#
#   cargo build --release -p corsair-tray -p corsair-settings
#   .\tools\install-local.ps1
param(
    [string]$Build = "$PSScriptRoot\..\target\release",
    # Copy settings from here if there are none yet (Roaming and Local inside).
    [string]$SettingsFrom = ''
)
$ErrorActionPreference = 'Stop'
$dir = "$env:LOCALAPPDATA\Programs\corsair-tray"
$exes = 'corsair-tray.exe', 'corsair-settings.exe'
foreach ($e in $exes) {
    if (-not (Test-Path "$Build\$e")) { throw "Not built: $Build\$e" }
}

# An open settings window saves and closes; the tray app puts the mouse back in
# hardware mode before it ends. Never kill it.
Get-Process corsair-settings -ErrorAction SilentlyContinue | ForEach-Object { [void]$_.CloseMainWindow() }
if (Get-Process corsair-tray -ErrorAction SilentlyContinue) {
    Start-Process "$Build\corsair-tray.exe" '--quit' -Wait
}
$until = (Get-Date).AddSeconds(15)
while (Get-Process corsair-tray, corsair-settings -ErrorAction SilentlyContinue) {
    if ((Get-Date) -gt $until) { throw 'The running app did not quit. Nothing was changed.' }
    Start-Sleep -Milliseconds 200
}

$first = -not (Test-Path $dir)
New-Item -ItemType Directory -Force $dir | Out-Null
foreach ($e in $exes) { Copy-Item "$Build\$e" $dir -Force }

if ($SettingsFrom) {
    foreach ($f in @("Roaming\corsair-tray\config.toml", $env:APPDATA), @("Local\corsair-tray\dpi-stage.txt", $env:LOCALAPPDATA)) {
        $source = "$SettingsFrom\$($f[0])"
        $target = Join-Path "$($f[1])\corsair-tray" (Split-Path $f[0] -Leaf)
        if ((Test-Path $source) -and -not (Test-Path $target)) {
            New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
            Copy-Item $source $target
            Write-Host "Copied settings to $target"
        }
    }
}

# An update leaves the user's choice alone.
if ($first) {
    Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' 'corsair-tray' "`"$dir\corsair-tray.exe`""
}
# Through Explorer, so the app isn't a child of this terminal: some terminals end
# everything they started when they close, and a killed app leaves the mouse in
# software mode.
Start-Process explorer.exe "`"$dir\corsair-tray.exe`""
Write-Host "Installed in $dir and started."
