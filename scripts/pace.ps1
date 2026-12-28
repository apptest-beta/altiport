# Holds back the engine build while other jobs compile, so that never more than two compilers run on this laptop.
# Every second: at most as many engine compilers run as target\.q\pace.txt says; the others are paused, not killed, and lose no work.
param([int]$Owner, [string]$Folder)
Add-Type -Namespace Q -Name P -MemberDefinition '[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr h); [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr h);'
$file = Join-Path $PSScriptRoot '..\target\.q\pace.txt'
# Windows gives the number of a finished process to a new one, so a process is known by its number and start time together.
function Get-Key($p) { try { "$($p.Id)-$($p.StartTime.Ticks)" } catch { $null } }
$kind = @{}; $paused = @{}
while (Get-Process -Id $Owner -ErrorAction SilentlyContinue) {
  $allowed = 99; try { $allowed = [int](Get-Content $file -ErrorAction Stop) } catch {}
  $all = @(Get-Process rustc -ErrorAction SilentlyContinue | ForEach-Object { $k = Get-Key $_; if ($k) { [pscustomobject]@{ Key = $k; P = $_; Cpu = $_.CPU } } })
  if ($all | Where-Object { -not $kind.ContainsKey($_.Key) }) {
    $lines = @{}; Get-CimInstance Win32_Process -Filter "Name='rustc.exe'" | ForEach-Object { $lines[[int]$_.ProcessId] = $_.CommandLine }
    foreach ($a in $all) { if (-not $kind.ContainsKey($a.Key) -and $lines[$a.P.Id]) { $kind[$a.Key] = [bool]($lines[$a.P.Id] -like "*$Folder*") } }
  }
  $mine = @($all | Where-Object { $kind[$_.Key] } | Sort-Object Cpu -Descending)
  $running = @($mine | Where-Object { -not $paused[$_.Key] })
  $waiting = @($mine | Where-Object { $paused[$_.Key] })
  if ($running.Count -gt $allowed) { $running | Select-Object -Skip $allowed | ForEach-Object { try { [void][Q.P]::NtSuspendProcess($_.P.Handle); $paused[$_.Key] = $true } catch {} } }
  elseif ($waiting.Count -and $running.Count -lt $allowed) { $waiting | Select-Object -First ($allowed - $running.Count) | ForEach-Object { try { [void][Q.P]::NtResumeProcess($_.P.Handle); $paused.Remove($_.Key) } catch {} } }
  Start-Sleep -Milliseconds 1000
}
foreach ($p in @(Get-Process rustc -ErrorAction SilentlyContinue)) { $k = Get-Key $p; if ($k -and $paused[$k]) { [void][Q.P]::NtResumeProcess($p.Handle) } }
