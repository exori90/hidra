# Put the Windows installer, the Linux packages and the Mac app of this version, from target\dist,
# on GitHub, in two steps:
#   Release.ps1            a draft, which only the owner of the repo can see
#   Release.ps1 -Publish   makes that draft public. The installed apps offer it as
#                          an update within a few hours.
# The notes are docs\releases\<version>.md. Push the commit first, then run
# tools\Publish.ps1, tools\Publish-Linux.ps1 and tools\Publish-MacOS.ps1.
#
# A beta is called that in the title and the notes only. The apps ask GitHub for
# its "latest" release, which is never one marked as a pre-release, and they can't
# read a tag such as v0.8.0-beta.
param([switch]$Publish)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$repo = 'exori90/hidra'
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$tag = "v$version"
$setup = "$root\target\dist\hidra-setup-$version.exe"
$files = $setup, "$root\target\dist\hidra_${version}_amd64.deb", "$root\target\dist\hidra-$version-linux-x86_64.tar.gz", "$root\target\dist\hidra-$version-macos.dmg"
$notes = "$root\docs\releases\$version.md"
$title = if ([version]$version -lt [version]'1.0.0') { "Hidra $version beta" } else { "Hidra $version" }

if ((Get-AuthenticodeSignature $setup).Status -ne 'Valid') { throw "$setup is missing or not signed." }
$notes, $files | ForEach-Object { $_ } | Where-Object { -not (Test-Path $_) } | ForEach-Object { throw "$_ is missing." }
if (git -C $root status --porcelain) { throw 'There are uncommitted changes.' }
git -C $root fetch -q origin main
$commit = git -C $root rev-parse HEAD
if ($commit -ne (git -C $root rev-parse origin/main)) { throw 'Push main first.' }

if (-not $Publish) {
    gh release create $tag @files --repo $repo --draft --target $commit --title $title --notes-file $notes
    if ($LASTEXITCODE -ne 0) { throw 'GitHub did not take the draft.' }
    return
}

$draft = gh release view $tag --repo $repo --json isDraft,assets | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or -not $draft.isDraft) { throw "There is no draft for $tag." }
foreach ($file in $files) {
    $there = @($draft.assets | Where-Object name -eq (Split-Path $file -Leaf))
    $hash = 'sha256:' + (Get-FileHash $file -Algorithm SHA256).Hash.ToLower()
    if ($there.Count -ne 1 -or $there[0].digest -ne $hash) { throw "The draft has another $(Split-Path $file -Leaf) than target\dist." }
}
gh release edit $tag --repo $repo --draft=false --latest --target $commit --title $title --notes-file $notes
if ($LASTEXITCODE -ne 0) { throw 'GitHub did not publish the release.' }
