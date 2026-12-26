<#
.SYNOPSIS
  Packs the release build that already exists into a per-user installer. Builds nothing.

.DESCRIPTION
  Build first, as docs\INSTALLER.md describes:

      npm run release

  then run this from the repository root (or `npm run installer`):

      .\tools\make-installer.ps1

  What it does, in order:

    1. Checks that target\release\wowos.exe, wowos-guard.exe and ui\dist are there, and that they
       are what the sources say. It stops, listing every problem, when
         - wowos.exe does not contain the pages that are in ui\dist (it was built without
           `--features wowos/custom-protocol`, so its windows would show nothing, or before the last
           `npm run build`),
         - ui\dist is older than the interface sources,
         - wowos.exe or wowos-guard.exe is older than a file it was built from. "Built from" is
           what cargo itself recorded in target\release\wowos.d and wowos-guard.d: the files the
           compiler read, and the embedded interface files from ui\dist. A file that is only in the
           tests does not count, and one that has been removed since does. A newer Cargo.toml or
           Cargo.lock only gives a warning, because cargo may rightly leave the program alone,
         - wowos.exe or wowos-guard.exe names a folder of this computer, which usually means the
           Windows user name of whoever built it (it was built with `cargo build` alone; tools\release.mjs
           says how that comes about, and does the search).
       Each program is compared only with its own list. -AllowStale turns the stop into warnings.
    2. Writes THIRD-PARTY-LICENSES.txt with tools\licences.mjs (it stops here if a licence is
       missing, unrecognised or copyleft).
    3. Puts everything that goes beside wowos.exe in target\installer-staging\: wowos-guard.exe, the
       licence list and, for builds with the gnu toolchain, WebView2Loader.dll.
    4. Runs `tauri bundle` (the copy in node_modules, never one fetched from the internet), which
       packs those files with the NSIS toolset; it does not compile anything. The settings for it are
       in src-tauri\tauri.bundle.conf.json and the install and uninstall steps are in
       src-tauri\installer\hooks.nsh. src-tauri\tauri.conf.json is not touched.
    5. Prints where the installer is, its size and its SHA-256.

  The first run downloads the NSIS toolset into the Tauri CLI's cache in your user profile.
  Needs Node.js, the repository's npm packages (`npm install`), and `cargo` on the PATH for the
  licence list (`. .\tools\dev-env.ps1` first if you build without Microsoft's tools).

  The script never runs the installer it makes. Installing changes the computer it is run on, so
  that is for a person to decide.

.PARAMETER AllowStale
  Pack what is there even when step 1 finds a problem: the installer then carries a program that
  does not match the sources, or one whose windows show nothing. For looking at the installer
  itself, never for something to hand to anyone.
#>
param([switch]$AllowStale)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$release = Join-Path $root 'target\release'
$staging = Join-Path $root 'target\installer-staging'
$tauri = Join-Path $root 'node_modules\.bin\tauri.cmd'

# Says what is wrong, plainly (a thrown error would repeat it inside a stack trace), and ends with 1.
function Fail([string]$message) {
    [Console]::Error.WriteLine("make-installer: $message")
    exit 1
}

# The files under the given places (folders are searched, files taken as they are), leaving out the
# file names that match one of the patterns in $leave.
function Get-InputFiles([string[]]$places, [string[]]$leave = @()) {
    foreach ($place in $places) {
        $full = Join-Path $root $place
        if (Test-Path -LiteralPath $full -PathType Container) {
            $found = Get-ChildItem -LiteralPath $full -Recurse -File -ErrorAction SilentlyContinue
        } elseif (Test-Path -LiteralPath $full) {
            $found = Get-Item -LiteralPath $full
        } else {
            continue
        }
        foreach ($file in $found) {
            $name = $file.Name
            if (-not ($leave | Where-Object { $name -like $_ })) { $file }
        }
    }
}

function Format-Time([datetime]$time) { $time.ToString('yyyy-MM-dd HH:mm:ss') }

# A path inside the repository, written from the repository's root.
function Get-ShortPath([string]$path) {
    if ($path.StartsWith($root + '\', [StringComparison]::OrdinalIgnoreCase)) { $path.Substring($root.Length + 1) } else { $path }
}

# 1. What must already exist.
$buildHint = "Build it first:`n    npm run release"
foreach ($name in 'wowos.exe', 'wowos-guard.exe') {
    if (-not (Test-Path (Join-Path $release $name))) { Fail "target\release\$name is missing. $buildHint" }
}
if (-not (Test-Path (Join-Path $root 'ui\dist\index.html'))) { Fail "ui\dist is missing. $buildHint" }
if (-not (Test-Path $tauri)) {
    Fail 'the Tauri command-line tool is not installed (node_modules\.bin\tauri.cmd is missing). Run  npm install  first.'
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Fail 'cargo is not on the PATH, and the licence list needs it. If you build without Microsoft''s tools, run  . .\tools\dev-env.ps1  first.'
}

# ...and that it is what the sources say. Everything wrong is collected and reported together.
$problems = New-Object System.Collections.Generic.List[string]
$wowos = Get-Item (Join-Path $release 'wowos.exe')
$guard = Get-Item (Join-Path $release 'wowos-guard.exe')

# The program's windows load their pages from inside wowos.exe, but only in a build made with
# `--features wowos/custom-protocol`; without it they ask a development server that nobody runs in
# an installed copy, and show nothing. The pages are stored under their own names ("/index.html",
# "/assets/Dock-D8AHnllu.js"), in plain text, so every file in ui\dist must be found in the program's
# bytes. That also tells a program built from an older ui\dist, but only by the names that Vite
# changes with the content (scripts and styles); a page whose name stays the same (index.html) is
# caught by the list of what the program was built from, below. The bytes are read once; they are
# also searched further down for the web loader.
$exeText = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($wowos.FullName))
$distRoot = (Resolve-Path (Join-Path $root 'ui\dist')).Path
$distFiles = @(Get-ChildItem -LiteralPath $distRoot -Recurse -File)
$notInside = @(foreach ($file in $distFiles) {
    $key = '/' + $file.FullName.Substring($distRoot.Length + 1).Replace('\', '/')
    if (-not $exeText.Contains($key)) { $key }
})
if ($notInside.Count -gt 0) {
    $problems.Add("wowos.exe does not contain $($notInside.Count) of the $($distFiles.Count) files in ui\dist (for example $($notInside[0])). Either it was built without --features wowos/custom-protocol, and its windows would show nothing, or it was built before the last npm run build.")
}

# ui\dist against the interface sources. The reference time is when the build wrote its own files
# (index.html and assets\); the files copied from ui\public keep their old times.
$indexPath = Join-Path $distRoot 'index.html'
$assetsPath = (Join-Path $distRoot 'assets') + '\'
$generated = @($distFiles | Where-Object { $_.FullName -eq $indexPath -or $_.FullName.StartsWith($assetsPath, [StringComparison]::OrdinalIgnoreCase) })
$distBuilt = ($generated | Sort-Object LastWriteTime | Select-Object -First 1).LastWriteTime
# The two tables lie with the core, and the pages are built from them too.
$pageInputs = 'ui\src', 'ui\public', 'ui\index.html', 'ui\vite.config.ts', 'ui\svelte.config.js', 'package.json',
    'crates\wowos-shell\src\settings_table.json', 'crates\wowos-shell\src\glass_steps.json'
$newer = @(Get-InputFiles $pageInputs -leave '*.test.*', '*.spec.*' | Where-Object { $_.LastWriteTime -gt $distBuilt } | Sort-Object LastWriteTime -Descending)
if ($newer.Count -gt 0) {
    $problems.Add("ui\dist was built at $(Format-Time $distBuilt), before $($newer.Count) interface file(s) last changed (the newest is $($newer[0].FullName.Substring($root.Length + 1)), $(Format-Time $newer[0].LastWriteTime)). Build both again.")
}

# What cargo says a program was built from: the dependency file it writes beside the program
# (target\release\wowos.d), a Makefile line "program: file file ..." in which a space inside a path is
# written "\ ". It lists the files the compiler read and none that it did not (a module that only the
# tests compile, a table that only the tests include), and it lists the interface files that are
# embedded (ui\dist\index.html and assets\...). So a program is compared with exactly what matters to
# it, and "build it again" can clear what is reported.
function Get-BuiltFrom([string]$depInfo) {
    $space = [string][char]1
    $files = New-Object System.Collections.Generic.List[string]
    foreach ($line in [System.IO.File]::ReadAllLines($depInfo)) {
        if ($line.StartsWith('#')) { continue }
        $colon = $line.IndexOf(': ')
        if ($colon -lt 0) { continue }
        foreach ($item in $line.Substring($colon + 2).Replace('\ ', $space).Split(' ')) {
            if ($item) { $files.Add($item.Replace($space, ' ')) }
        }
    }
    $files.ToArray()
}

# Each program against what it was built from. A listed file that is gone counts as a change: it is how
# a rebuilt ui\dist shows, whose scripts and styles get new names. The time to compare with is the earlier
# of the program's and the dependency file's: the bundler rewrites wowos.exe after it has packed it, and
# a program that looks newer than it is would hide a source that was edited in between.
# Not in the list, and not compared: Cargo.toml and Cargo.lock. Cargo leaves a program alone when a change
# there does not concern it, so a time test on them would refuse a correct build that "build it again" cannot
# clear; they only get a warning. `icons` is read by the build script, which the list does not show.
$programs = @(
    @{ File = $wowos; Extra = @('src-tauri\icons'); Manifests = @('src-tauri\Cargo.toml', 'crates\wowos-shell\Cargo.toml', 'crates\wowos-paint\Cargo.toml', 'Cargo.toml', 'Cargo.lock') },
    @{ File = $guard; Extra = @(); Manifests = @('crates\wowos-guard\Cargo.toml', 'crates\wowos-shell\Cargo.toml', 'Cargo.toml', 'Cargo.lock') }
)
$manifestNotes = New-Object System.Collections.Generic.List[string]
foreach ($program in $programs) {
    $name = $program.File.Name
    $depInfo = Join-Path $release ($program.File.BaseName + '.d')
    if (-not (Test-Path -LiteralPath $depInfo)) {
        $problems.Add("$name has no $($program.File.BaseName).d beside it in target\release, so it cannot be told what it was built from. Build it again.")
        continue
    }
    $depTime = (Get-Item -LiteralPath $depInfo).LastWriteTime
    $builtAt = if ($depTime -lt $program.File.LastWriteTime) { $depTime } else { $program.File.LastWriteTime }
    $gone = New-Object System.Collections.Generic.List[string]
    $changed = New-Object System.Collections.Generic.List[object]
    foreach ($listed in (Get-BuiltFrom $depInfo)) {
        $full = if ([System.IO.Path]::IsPathRooted($listed)) { $listed } else { Join-Path $root $listed }
        $full = [System.IO.Path]::GetFullPath($full)
        if (Test-Path -LiteralPath $full -PathType Container) {
            foreach ($file in (Get-ChildItem -LiteralPath $full -Recurse -File)) { if ($file.LastWriteTime -gt $builtAt) { $changed.Add($file) } }
        } elseif (Test-Path -LiteralPath $full -PathType Leaf) {
            $file = Get-Item -LiteralPath $full
            if ($file.LastWriteTime -gt $builtAt) { $changed.Add($file) }
        } else {
            $gone.Add((Get-ShortPath $full))
        }
    }
    foreach ($file in (Get-InputFiles $program.Extra)) { if ($file.LastWriteTime -gt $builtAt) { $changed.Add($file) } }
    if ($changed.Count -gt 0) {
        $newest = $changed | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        $problems.Add("$name was built at $(Format-Time $builtAt), before $($changed.Count) of the files it is built from last changed (the newest is $(Get-ShortPath $newest.FullName), $(Format-Time $newest.LastWriteTime)). Build it again.")
    }
    if ($gone.Count -gt 0) {
        $problems.Add("$name was built from $($gone.Count) file(s) that are not there any more (for example $($gone[0])): the interface has been built again since (npm run build gives its files new names), or a source was removed. Build it again.")
    }
    $manifests = @(Get-InputFiles $program.Manifests | Where-Object { $_.LastWriteTime -gt $builtAt } | Sort-Object LastWriteTime -Descending)
    if ($manifests.Count -gt 0) {
        $manifestNotes.Add("$name was built at $(Format-Time $builtAt), before $(Get-ShortPath $manifests[0].FullName) last changed ($(Format-Time $manifests[0].LastWriteTime)). If that was a change to a dependency, a feature or a build setting, build again; if not, cargo leaves the program alone and this stays.")
    }
}
foreach ($note in $manifestNotes) { Write-Warning $note }

# Whether a program says whose computer built it. The search is release.mjs's own: 1 means it found
# something, and it says what on a line for each program and folder.
$named = @(& node (Join-Path $root 'tools\release.mjs') --check)
$searched = $LASTEXITCODE
if ($searched -eq 1) {
    foreach ($line in ($named | Where-Object { $_ -like '*contains the name of the folder*' })) {
        $problems.Add("$line. Everyone who gets the setup file could read it there. Build with  npm run release, which leaves such names out.")
    }
} elseif ($searched -ne 0) {
    Fail "tools\release.mjs --check failed (exit code $searched); read what it printed above."
}

if ($problems.Count -gt 0) {
    $list = ($problems | ForEach-Object { "  - $_" }) -join "`n"
    if ($AllowStale) {
        Write-Warning "The build in target\release is not fit to be packed:`n$list`nGoing on because of -AllowStale. The installer will carry the program as it is: do not give it to anyone."
    } else {
        Fail "the build in target\release is not fit to be packed:`n$list`n$buildHint`nOr run with -AllowStale to pack it anyway, for looking at the installer only."
    }
}

# 2. The licence list. It stops the script when a component's licence is not acceptable.
Write-Host 'Writing the third-party licence list...'
& node (Join-Path $root 'tools\licences.mjs')
if ($LASTEXITCODE -ne 0) { Fail "tools\licences.mjs failed (exit code $LASTEXITCODE); read what it printed above." }

# 3. Everything that goes beside wowos.exe, in one folder that the bundle settings point at.
if (Test-Path $staging) { Remove-Item $staging -Recurse -Force }
New-Item -ItemType Directory -Force -Path $staging | Out-Null
Copy-Item (Join-Path $release 'wowos-guard.exe') $staging
Copy-Item (Join-Path $root 'THIRD-PARTY-LICENSES.txt') $staging
# Builds with Microsoft's tools link this loader in. Builds with the gnu toolchain load it as a
# DLL next to the program and do not start without it.
$loader = Join-Path $release 'WebView2Loader.dll'
$needsLoader = $exeText.Contains('WebView2Loader.dll')
$exeText = $null
if ($needsLoader) {
    if (-not (Test-Path $loader)) { Fail 'wowos.exe loads WebView2Loader.dll, but target\release\WebView2Loader.dll is missing. Build it again.' }
    Copy-Item $loader $staging
} elseif (Test-Path $loader) {
    Write-Host 'wowos.exe does not load WebView2Loader.dll, so it is not packed.'
}

# 4. Pack. --no-binary-patching leaves target\release\wowos.exe exactly as it was built (the
# patching only matters for the updater, which WowOS does not have). --no-sign: nothing is signed.
# The tool is the one npm installed for this repository: `npx tauri` would, without it, fetch
# whatever package of that name the registry has.
Write-Host 'Packing with the Tauri bundler (NSIS)...'
# The bundler rewrites wowos.exe a moment after it has written the setup file (seen twice: 0.1 s
# later, same size). If the bytes are the same, only the modification time has moved, to "just now",
# and the next run's check above would take an old program for a fresh one. So the time is noted
# first and put back afterwards, when the bytes are the same.
$exeHash = (Get-FileHash -Algorithm SHA256 $wowos.FullName).Hash
$exeTime = $wowos.LastWriteTime
$started = Get-Date
& $tauri bundle --bundles nsis --config src-tauri/tauri.bundle.conf.json --no-sign --no-binary-patching --ci
if ($LASTEXITCODE -ne 0) { Fail "tauri bundle failed (exit code $LASTEXITCODE)." }
if ((Get-FileHash -Algorithm SHA256 $wowos.FullName).Hash -eq $exeHash) {
    $now = Get-Item $wowos.FullName
    if ($now.LastWriteTime -ne $exeTime) {
        $now.LastWriteTime = $exeTime
        Write-Host "The bundler touched wowos.exe without changing it; its time is back to $(Format-Time $exeTime)."
    }
} else {
    Write-Warning 'wowos.exe is not the same file after bundling as before it. Build the program again before anything is done with this installer.'
}

# 5. Report. Only a setup file this run wrote counts: an older one left in the folder is not it.
$setup = Get-ChildItem (Join-Path $release 'bundle\nsis') -Filter '*-setup.exe' -ErrorAction SilentlyContinue |
    Where-Object { $_.LastWriteTime -ge $started } | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $setup) { Fail 'the bundler finished but wrote no new *-setup.exe under target\release\bundle\nsis.' }
$hash = (Get-FileHash -Algorithm SHA256 $setup.FullName).Hash
Write-Host ''
Write-Host "Installer : $($setup.FullName)"
Write-Host ("Size      : {0:N0} bytes ({1:N2} MB)" -f $setup.Length, ($setup.Length / 1MB))
Write-Host "SHA-256   : $hash"
Write-Host ("Carries   : wowos.exe built {0}, wowos-guard.exe built {1}" -f (Format-Time $wowos.LastWriteTime), (Format-Time $guard.LastWriteTime))
if ($problems.Count -gt 0) {
    Write-Warning 'Built with -AllowStale: the program inside does not match the sources. Do not give this installer to anyone.'
}
Write-Host 'Nothing has been installed. Neither the installer nor the uninstaller has ever been run: before trying it, read docs\INSTALLER.md (Trying it for the first time), and use a virtual machine or a spare Windows account.'
