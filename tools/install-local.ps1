# Install corsair-tray for the current user and start it. Run it again to
# update. Windows asks once for administrator rights:
#
# - The app has to run as administrator, or Windows drops the keys it sends to
#   programs that do. A scheduled task starts it that way at login, without a
#   question each time.
# - It goes to Program Files, where other programs can't replace it. An exe in
#   a folder they can write to must never be started as administrator.
#
# Run it from a normal terminal: started from a packaged app (MSIX), Windows
# may keep changes private to that app.
#
#   cargo build --release -p corsair-tray -p corsair-settings
#   .\tools\install-local.ps1
param(
    [string]$Build = "$PSScriptRoot\..\target\release",
    [switch]$Uninstall,
    # Set when the script starts itself as administrator.
    [string]$User,
    [string]$Log
)
$ErrorActionPreference = 'Stop'
$dir = "$env:ProgramFiles\corsair-tray"
$tasks = '\corsair-tray\'
$exes = 'corsair-tray.exe', 'corsair-settings.exe'

if (-not $Log) {
    if (-not $Uninstall) {
        $Build = (Resolve-Path $Build).Path
        foreach ($e in $exes) {
            if (-not (Test-Path "$Build\$e")) { throw "Not built: $Build\$e" }
        }
    }
    $me = [Security.Principal.WindowsIdentity]::GetCurrent()
    $log = [IO.Path]::GetTempFileName()
    $arguments = "-NoProfile -File `"$PSCommandPath`" -User $($me.User.Value) -Log `"$log`""
    if ($Uninstall) { $arguments += ' -Uninstall' } else { $arguments += " -Build `"$Build`"" }
    try {
        Start-Process (Get-Process -Id $PID).Path $arguments -Verb RunAs -WindowStyle Hidden -Wait
        Get-Content $log
    } catch {
        Write-Host "Nothing was changed: $($_.Exception.Message)"
    } finally {
        Remove-Item $log -ErrorAction SilentlyContinue
    }
    return
}

# From here on: as administrator.
function Stop-App {
    # An open settings window saves and closes; the tray app puts the mouse
    # back in hardware mode before it ends. Never kill it.
    Get-Process corsair-settings -ErrorAction SilentlyContinue | ForEach-Object { [void]$_.CloseMainWindow() }
    if (Get-Process corsair-tray -ErrorAction SilentlyContinue) {
        $quit = if ($Uninstall) { "$dir\corsair-tray.exe" } else { "$Build\corsair-tray.exe" }
        Start-Process $quit '--quit' -Wait
    }
    $until = (Get-Date).AddSeconds(15)
    while (Get-Process corsair-tray, corsair-settings -ErrorAction SilentlyContinue) {
        if ((Get-Date) -gt $until) { throw 'The running app did not quit. Nothing was changed.' }
        Start-Sleep -Milliseconds 200
    }
}

try {
    if ([Security.Principal.WindowsIdentity]::GetCurrent().User.Value -ne $User) {
        throw 'The administrator is another user. The app has to run as the user who uses the mouse.'
    }
    Stop-App
    if ($Uninstall) {
        Get-ScheduledTask -TaskPath $tasks -ErrorAction SilentlyContinue | Unregister-ScheduledTask -Confirm:$false
        foreach ($e in $exes) { Remove-Item "$dir\$e" -ErrorAction SilentlyContinue }
        Remove-Item $dir -ErrorAction SilentlyContinue # only if empty
        'Uninstalled. The settings are still in %APPDATA%\corsair-tray.' | Out-File $Log
        return
    }

    New-Item -ItemType Directory -Force $dir | Out-Null
    foreach ($e in $exes) { Copy-Item "$Build\$e" $dir -Force }

    # "At login" exits at once if the user turned "Start with Windows" off.
    # "Start" is for starting it by hand, without a question from Windows.
    $principal = New-ScheduledTaskPrincipal -UserId $User -LogonType Interactive -RunLevel Highest
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit ([TimeSpan]::Zero) -Priority 4 -MultipleInstances IgnoreNew
    $login = New-ScheduledTaskAction -Execute "$dir\corsair-tray.exe" -Argument '--login'
    $start = New-ScheduledTaskAction -Execute "$dir\corsair-tray.exe"
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User $User
    Register-ScheduledTask -TaskPath $tasks -TaskName 'At login' -Action $login -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
    Register-ScheduledTask -TaskPath $tasks -TaskName 'Start' -Action $start -Principal $principal -Settings $settings -Force | Out-Null

    # Earlier versions: a Run value and a copy in the user's own folder.
    Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' 'corsair-tray' -ErrorAction SilentlyContinue
    $old = "$env:LOCALAPPDATA\Programs\corsair-tray"
    foreach ($e in $exes) { Remove-Item "$old\$e" -ErrorAction SilentlyContinue }
    Remove-Item $old -ErrorAction SilentlyContinue # only if empty

    Start-ScheduledTask -TaskPath $tasks -TaskName 'Start'
    "Installed in $dir and started." | Out-File $Log
} catch {
    "Failed: $($_.Exception.Message)" | Out-File $Log
    # Don't leave the user without the app they had.
    if (-not (Get-Process corsair-tray -ErrorAction SilentlyContinue)) {
        foreach ($exe in "$dir\corsair-tray.exe", "$env:LOCALAPPDATA\Programs\corsair-tray\corsair-tray.exe") {
            if (Test-Path $exe) { Start-Process explorer.exe "`"$exe`""; break }
        }
    }
}
