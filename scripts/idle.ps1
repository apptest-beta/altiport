# Runs a command so gently that games and renders keep the machine: idle priority, efficiency cores only.
# This laptop makes random compute errors under load, so a compiler that crashes (not one that reports
# an error in the code) is simply run again. Usage: idle.ps1 <exe> <args...>
$me = [System.Diagnostics.Process]::GetCurrentProcess()
$me.PriorityClass = 'Idle'
# i9-14900HX: threads 0-15 are the 8 fast cores, 16-31 the 16 efficiency cores. Child processes inherit this.
if ([Environment]::ProcessorCount -eq 32) { $me.ProcessorAffinity = [IntPtr]0xFFFF0000L }
$exe, $rest = $args
$crash = '0xc0000005|0xc000001d|0xc0000374|0xc0000409|0xc000012d|ACCESS_VIOLATION|ILLEGAL_INSTRUCTION|HEAP_CORRUPTION|STACK_BUFFER_OVERRUN|internal compiler error|INTERNAL COMPILER ERROR|compiler unexpectedly panicked|C1001|C1060|LNK1000|found invalid metadata|can.t find crate for|failed to mmap|out of memory'
for ($try = 1; $try -le 8; $try++) {
  $log = & $exe @rest 2>&1 | ForEach-Object { "$_" }
  $code = $LASTEXITCODE
  if ($code -eq 0 -or -not ($log -match $crash)) { break }
  "== attempt ${try}: a tool crashed, not the code: $(($log -match $crash | Select-Object -First 1))"
  Start-Sleep -Seconds 3
}
$log
exit $code
