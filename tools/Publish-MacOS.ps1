# Get the Mac app that GitHub built from this commit: target\dist\hidra-<version>-macos.dmg.
# Needs a Mac to build, so push first and wait for the checks.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$repo = 'exori90/hidra'
$commit = git -C $root rev-parse HEAD
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$run = gh run list --repo $repo --workflow check.yml --branch main --event push --commit $commit --status success --json databaseId --jq '.[0].databaseId'
if ($LASTEXITCODE -ne 0 -or -not $run) { throw "The checks of $commit have not passed on main." }
$temp = New-Item -ItemType Directory "$([IO.Path]::GetTempPath())\hidra-$([guid]::NewGuid())"
try {
    gh run download $run --repo $repo --name macos --dir $temp
    if ($LASTEXITCODE -ne 0) { throw 'GitHub did not give the app.' }
    $null = New-Item -ItemType Directory -Force "$root\target\dist"
    Copy-Item "$temp\dist\hidra-$version-macos.dmg" "$root\target\dist" -Force
} finally {
    Remove-Item $temp -Recurse -Force
}
Get-Item "$root\target\dist\hidra-$version-macos.dmg"
