<#
.SYNOPSIS
  Downloads the llvm-mingw toolchain into .toolchain\ for building without Microsoft's Build Tools.

.DESCRIPTION
  Fetches one pinned release of llvm-mingw (ISC licence) from its GitHub releases, checks the
  SHA-256 of the archive, and unpacks it inside the repository. It also installs the matching Rust
  toolchain with rustup. Nothing is installed system-wide and no administrator rights are needed.

  About 190 MB to download and 720 MB on disk.
#>
$ErrorActionPreference = 'Stop'

$version = '20261215'
$name = "llvm-mingw-$version-ucrt-x86_64"
$url = "https://github.com/mstorsjo/llvm-mingw/releases/download/$version/$name.zip"
$sha256 = '3a8a99a53ba23f48e8f9c41214e3170a97aeb1b0b7d9dd2eb4e2c514669a2797'

$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root '.toolchain'
$zip = Join-Path $dest "dl\$name.zip"

if (Test-Path (Join-Path $dest "$name\bin\clang.exe")) {
    Write-Host "$name is already in place."
} else {
    New-Item -ItemType Directory -Force -Path (Split-Path $zip) | Out-Null
    if (-not (Test-Path $zip)) {
        Write-Host "Downloading $url"
        & curl.exe -L --fail --retry 5 --retry-delay 3 -o $zip $url
        if ($LASTEXITCODE -ne 0) { throw "Download failed (curl exit code $LASTEXITCODE)." }
    }
    $actual = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
    if ($actual -ne $sha256) {
        Remove-Item $zip
        throw "Checksum mismatch: expected $sha256, got $actual. The download was deleted."
    }
    Write-Host 'Checksum matches. Unpacking...'
    & tar.exe -xf $zip -C $dest
    if ($LASTEXITCODE -ne 0) { throw "Unpacking failed (tar exit code $LASTEXITCODE)." }
}

Write-Host 'Installing the Rust toolchain stable-x86_64-pc-windows-gnullvm (skipped if present)...'
& rustup toolchain install stable-x86_64-pc-windows-gnullvm --profile minimal
if ($LASTEXITCODE -ne 0) { throw "rustup failed (exit code $LASTEXITCODE)." }

Write-Host ''
Write-Host 'Done. In each new terminal run:  . .\tools\dev-env.ps1'
