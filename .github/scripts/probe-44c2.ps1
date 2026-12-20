# TEMPORARY probe for TASK-44c27a5c7d03: runs a command with a bound, and on
# expiry prints the process tree and the loopback connections before killing.
param([int]$Minutes, [string]$Command)
$ErrorActionPreference = 'Continue'
Write-Host "probe: $Command (bound ${Minutes}m)"
where.exe git
git --exec-path
$p = Start-Process -FilePath 'cmd.exe' -ArgumentList '/d', '/c', $Command -NoNewWindow -PassThru
$null = $p.Handle
$started = Get-Date
if ($p.WaitForExit($Minutes * 60 * 1000)) {
  Write-Host "probe: exited $($p.ExitCode) after $([int]((Get-Date) - $started).TotalSeconds)s"
  exit $p.ExitCode
}
Write-Host "::error::probe: still running after ${Minutes}m, process table follows"
$all = Get-CimInstance Win32_Process
$all | Where-Object { $_.Name -match 'git|ank|sh|bash|integration|cargo|nextest|ssh|remote' } |
  Sort-Object CreationDate |
  Format-Table ProcessId, ParentProcessId, CreationDate, Name, CommandLine -AutoSize -Wrap | Out-String -Width 400 | Write-Host
Write-Host "probe: loopback TCP connections"
Get-NetTCPConnection -ErrorAction SilentlyContinue | Where-Object { $_.RemoteAddress -eq '127.0.0.1' -or $_.LocalAddress -eq '127.0.0.1' } |
  Format-Table LocalPort, RemotePort, State, OwningProcess -AutoSize | Out-String -Width 200 | Write-Host
taskkill /T /F /PID $p.Id
exit 124
