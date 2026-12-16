# Publish target\dist\hidra-setup-<version>.exe as a GitHub release. The installed
# apps offer it as an update within a few hours. Run tools\Publish.ps1 first, and
# push the commit it was built from.
param([Parameter(Mandatory)][string]$Notes)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$setup = "$root\target\dist\hidra-setup-$version.exe"
if ((Get-AuthenticodeSignature $setup).Status -ne 'Valid') { throw "$setup is missing or not signed." }
if (git -C $root status --porcelain --untracked-files=no) { throw 'There are uncommitted changes.' }
git -C $root fetch -q origin main
$commit = git -C $root rev-parse HEAD
if ($commit -ne (git -C $root rev-parse origin/main)) { throw 'Push main first.' }
gh release create "v$version" $setup --repo exori90/hidra --target $commit --title "Hidra $version" --notes $Notes
if ($LASTEXITCODE -ne 0) { throw 'GitHub did not take the release.' }
