# Lists the network connections that WowOS and its web engine open. There should be none. It looks five times a second at the TCP connections there
# are, so one that is over between two looks is not seen, and neither is UDP.
#
#   .\tools\watch-network.ps1                       target\release\wowos.exe, for a minute
#   .\tools\watch-network.ps1 -Seconds 600          for ten minutes
#   .\tools\watch-network.ps1 -Program <wowos.exe>  another build
#
# It looks at the connections themselves. The engine's own network log is not enough: it leaves out what the engine's
# libraries ask for by themselves. The program runs in safe mode with a throwaway profile, and it runs twice, because some of
# what the engine does begins with the second start in the same folder. No other copy of WowOS may run meanwhile.
#
# Exit code: 0 nothing was contacted, 1 something was, 2 the check could not be made.
param([string]$Program, [int]$Seconds = 60)

$root = Split-Path -Parent $PSScriptRoot
if (-not $Program) { $Program = Join-Path $root 'target\release\wowos.exe' }
if (-not (Test-Path $Program)) { "there is no program at $Program"; exit 2 }
if (Get-Process wowos -ErrorAction SilentlyContinue) { 'a copy of WowOS is running; quit it first'; exit 2 }
$folder = Join-Path ([IO.Path]::GetTempPath()) "wowos-watch-network-$PID"

# Runs the program for a while. Says what was connected to, by which part, and when it was first seen.
function Watch-Run([int]$for) {
    $env:WOWOS_PROFILE = $folder
    $run = Start-Process -FilePath $Program -ArgumentList '--safe', '--quit-after', "$for" -PassThru
    $null = $run.Handle
    Remove-Item Env:WOWOS_PROFILE
    $parts = @{ [int]$run.Id = 'the program' }
    $seen = [ordered]@{}
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $again = 0
    while (-not $run.HasExited -and $clock.Elapsed.TotalSeconds -lt $for + 20) {
        if ($clock.ElapsedMilliseconds -ge $again) {
            $again = $clock.ElapsedMilliseconds + 2000
            foreach ($one in Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -Property ProcessId, CommandLine) {
                if ($one.CommandLine -and $one.CommandLine.Contains($folder)) {
                    $parts[[int]$one.ProcessId] = if ($one.CommandLine -match '--utility-sub-type=([\w.]+)') { $Matches[1] }
                        elseif ($one.CommandLine -match '--type=([\w-]+)') { $Matches[1] } else { 'browser' }
                }
            }
        }
        foreach ($one in Get-NetTCPConnection -ErrorAction SilentlyContinue) {
            $part = $parts[[int]$one.OwningProcess]
            # One that waits for others, one that is only being made, and those to this computer do not count.
            if ($part -and $one.State -notin 'Listen', 'Bound' -and $one.RemoteAddress -notmatch '^(127\.|::1$|::ffff:127\.)') {
                $what = "$part -> $($one.RemoteAddress) port $($one.RemotePort)"
                if (-not $seen.Contains($what)) { $seen[$what] = $clock.Elapsed.TotalSeconds }
            }
        }
        Start-Sleep -Milliseconds 200
    }
    # Only for what never came: a run of nothing would look like a run without connections.
    if ($parts.Count -lt 3) { return @('the web engine did not start') }
    $seen.Keys | ForEach-Object { '{0}, first seen after {1:n1} s' -f $_, $seen[$_] }
}

$first = @(Watch-Run 12)
Start-Sleep -Seconds 2
$second = @(Watch-Run $Seconds)
Start-Sleep -Seconds 1
Remove-Item -Recurse -Force $folder -ErrorAction SilentlyContinue
foreach ($line in $first) { "first start:  $line" }
foreach ($line in $second) { "second start: $line" }
if ($first + $second -contains 'the web engine did not start') { exit 2 }
if ($first.Count + $second.Count -eq 0) { "nothing was contacted in 12 and $Seconds seconds"; exit 0 }
exit 1
