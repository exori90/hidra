# Build the Linux packages in a container: target\dist\hidra_<version>_amd64.deb and
# hidra-<version>-linux-x86_64.tar.gz. Needs Docker.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
docker build -q -t hidra-build "$root\packaging\linux"
if ($LASTEXITCODE -ne 0) { throw 'The container could not be made.' }
docker run --rm -v "${root}:/src" -v hidra-build-target:/target -v hidra-build-cargo:/root/.cargo/registry hidra-build bash tools/package-linux.sh /src/target/dist
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
