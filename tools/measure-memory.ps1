# Prints what a running WowOS costs: the private memory of the program and of its web engine's processes, and
# the processor time both use. Start WowOS first, the same way each time you want to compare (`--safe` leaves your
# taskbar alone), leave it alone for a few seconds, then run this.
#
#   .\tools\measure-memory.ps1              memory only
#   .\tools\measure-memory.ps1 -Over 15     and the processor time used over the next 15 seconds
#
# The engine's processes are found by descent from wowos.exe, so this works whatever data folder it runs with.
param([int]$Over = 0)

$program = @(Get-Process wowos -ErrorAction SilentlyContinue)
if ($program.Count -ne 1) { "found $($program.Count) running copies of wowos.exe; this needs exactly one"; exit 1 }
$program = $program[0]

# A process id can be used again after its process has ended, so a child must also be younger than the program.
$all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine, CreationDate
$engine = @()
$wave = @($program.Id)
while ($wave.Count) {
    $next = @($all | Where-Object { $wave -contains [int]$_.ParentProcessId -and $_.CreationDate -ge $program.StartTime })
    $engine += @($next | Where-Object { $_.Name -eq 'msedgewebview2.exe' })
    $wave = @($next | ForEach-Object { [int]$_.ProcessId })
}

$rows = @($engine | ForEach-Object {
    $kind = if ($_.CommandLine -match '--type=([a-z-]+)') { $Matches[1] } else { 'browser' }
    $process = Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue
    if ($process) { [pscustomobject]@{ kind = $kind; mb = [math]::Round($process.PrivateMemorySize64 / 1MB, 1) } }
})
$parts = ($rows | Sort-Object mb -Descending | ForEach-Object { "$($_.kind)=$($_.mb)" }) -join ' '
$sum = [math]::Round(($rows | Measure-Object mb -Sum).Sum, 1)
$own = [math]::Round($program.PrivateMemorySize64 / 1MB, 1)
"memory in MB: total=$([math]::Round($sum + $own, 1)) program=$own engine=$sum in $($rows.Count) processes :: $parts"

if ($Over -gt 0) {
    $used = { param($id) (Get-Process -Id $id -ErrorAction SilentlyContinue).TotalProcessorTime.TotalMilliseconds }
    $list = @([pscustomobject]@{ kind = 'program'; id = $program.Id; before = 0.0; share = 0.0 })
    $list += @($engine | ForEach-Object { [pscustomobject]@{ kind = $(if ($_.CommandLine -match '--type=([a-z-]+)') { $Matches[1] } else { 'browser' }); id = [int]$_.ProcessId; before = 0.0; share = 0.0 } })
    $watch = [Diagnostics.Stopwatch]::StartNew()
    foreach ($one in $list) { $one.before = & $used $one.id }
    Start-Sleep -Seconds $Over
    $span = $watch.Elapsed.TotalMilliseconds
    foreach ($one in $list) { $one.share = 100 * ((& $used $one.id) - $one.before) / $span }
    $others = @($list | Select-Object -Skip 1 | Sort-Object share -Descending)
    $parts = ($others | ForEach-Object { '{0}={1:n2}' -f $_.kind, $_.share }) -join ' '
    # Windows counts this time in steps of about 16 ms, so a short span gives only a rough answer.
    'processor time over {0:n0} s, in % of one core: program={1:n2} engine={2:n2} :: {3}' -f ($span / 1000), $list[0].share, ($others | Measure-Object share -Sum).Sum, $parts
}
