# Build, sign and package a release: target\dist\hidra-setup-<version>.exe
# The version is the one in Cargo.toml. Needs the Windows SDK, Inno Setup 6 and
# a connected SimplySign Desktop. There is no unsigned installer: without a
# signature Windows refuses to start the app (uiAccess).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is missing.' }

python -I "$PSScriptRoot\gen_licenses.py" --check
if ($LASTEXITCODE -ne 0) { throw 'The licence texts are out of date.' }

# Its own folder, so a normal build never picks up the uiAccess manifest.
$target = "$root\target\publish"
$env:HIDRA_UIACCESS = '1'
try {
    cargo build --release --locked --manifest-path "$root\Cargo.toml" --target-dir $target -p hidra -p hidra-settings
    if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
} finally {
    Remove-Item Env:HIDRA_UIACCESS
}
$bin = "$target\release"
& "$PSScriptRoot\Sign.ps1" "$bin\hidra.exe" "$bin\hidra-settings.exe"

# $q is a quote and $f the quoted file, in Inno Setup's own notation.
$shell = (Get-Process -Id $PID).Path
& $iscc /Qp "/DVersion=$version" "/DBin=$bin" "/Ssign=`$q$shell`$q -NoProfile -File `$q$PSScriptRoot\Sign.ps1`$q `$f" "$root\installer\hidra.iss"
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed.' }
# To look up the addresses of a crash report. These aren't shipped.
$symbols = New-Item -ItemType Directory -Force "$root\target\dist\symbols-$version"
Copy-Item "$bin\hidra.pdb", "$bin\hidra_settings.pdb" $symbols
Get-Item "$root\target\dist\hidra-setup-$version.exe" | Select-Object FullName, Length
