<#
.SYNOPSIS
  Prepares the current terminal to build WowOS without Microsoft's C++ Build Tools.

.DESCRIPTION
  Dot-source this script:

      . .\tools\dev-env.ps1

  It puts the llvm-mingw toolchain from .toolchain\ first on PATH and selects the matching Rust
  toolchain for this terminal only. Nothing is installed and no machine setting is changed.
  Run tools\get-toolchain.ps1 once beforehand.

  If you have the Build Tools installed you do not need this script: the default Rust toolchain
  for Windows works as it is.

.PARAMETER Jobs
  Parallel compiler jobs. Lower it on machines that are short of memory.
#>
param([int]$Jobs = 4)

$root = Split-Path -Parent $PSScriptRoot
$toolchains = Join-Path $root '.toolchain'
$found = $null
if (Test-Path $toolchains) {
    $found = Get-ChildItem $toolchains -Directory -Filter 'llvm-mingw-*' |
        Sort-Object Name -Descending | Select-Object -First 1
}
if (-not $found) {
    Write-Warning 'No llvm-mingw toolchain in .toolchain\. Run tools\get-toolchain.ps1 first.'
    return
}

$bin = Join-Path $found.FullName 'bin'
if (($env:PATH -split ';') -notcontains $bin) { $env:PATH = "$bin;$env:PATH" }
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnullvm'
$env:CARGO_BUILD_JOBS = "$Jobs"

Write-Host "Rust toolchain : $env:RUSTUP_TOOLCHAIN"
Write-Host "Linker and rc  : $bin"
Write-Host "Parallel jobs  : $Jobs"
