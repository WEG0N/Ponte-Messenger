<#
.SYNOPSIS
  Mede RAM e CPU da ÁRVORE INTEIRA de processos de um app (incluindo filhos msedgewebview2.exe).

.DESCRIPTION
  Inicia o executável, amostra a cada -IntervalMs até ele terminar e grava samples.csv.
  Métricas por amostra (somadas na árvore):
    ws_private_mb  — "Working Set - Private" (o que o Gerenciador de Tarefas mostra como Memória)
    ws_mb          — Working Set total (inclui páginas compartilhadas; superestima)
    private_mb     — Private Bytes (commit)
    cpu_pct        — % de CPU da máquina inteira (100 % = todos os núcleos)
    procs          — número de processos na árvore
#>
param(
  [Parameter(Mandatory)] [string] $Exe,
  [Parameter(Mandatory)] [string] $OutDir,
  [int] $IntervalMs = 1000,
  [hashtable] $Env = @{}
)

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$csv = Join-Path $OutDir 'samples.csv'
't_ms,procs,ws_private_mb,ws_mb,private_mb,cpu_pct,names' | Out-File -Encoding utf8 $csv

foreach ($k in $Env.Keys) { [Environment]::SetEnvironmentVariable($k, $Env[$k], 'Process') }
$root = Start-Process -FilePath $Exe -PassThru
$cores = [Environment]::ProcessorCount
$startMs = [DateTimeOffset]::new($root.StartTime).ToUnixTimeMilliseconds()
@{ root_pid = $root.Id; start_ms = $startMs; cores = $cores; exe = $Exe } |
  ConvertTo-Json | Out-File -Encoding utf8 (Join-Path $OutDir 'run.json')

function Get-Tree([int] $rootPid) {
  # Coleções tipadas: com arrays do PowerShell, uma lista de 1 item vira escalar e `+=` SOMA os PIDs.
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name
  $kids = [Collections.Generic.Dictionary[int, Collections.Generic.List[int]]]::new()
  $names = [Collections.Generic.Dictionary[int, string]]::new()
  foreach ($p in $all) {
    $id = [int]$p.ProcessId; $parent = [int]$p.ParentProcessId
    $names[$id] = $p.Name
    if ($id -eq $parent) { continue }
    if (-not $kids.ContainsKey($parent)) { $kids[$parent] = [Collections.Generic.List[int]]::new() }
    $kids[$parent].Add($id)
  }
  $out = [Collections.Generic.List[object]]::new()
  $queue = [Collections.Generic.Queue[int]]::new(); $queue.Enqueue($rootPid)
  $visited = [Collections.Generic.HashSet[int]]::new()
  while ($queue.Count -gt 0) {
    $id = $queue.Dequeue()
    if (-not $visited.Add($id)) { continue }
    if ($names.ContainsKey($id)) { $out.Add([pscustomobject]@{ Id = $id; Name = $names[$id] }) }
    if ($kids.ContainsKey($id)) { foreach ($k in $kids[$id]) { $queue.Enqueue($k) } }
  }
  , $out
}

$prevCpu = @{}; $prevT = [Diagnostics.Stopwatch]::StartNew()
while (-not $root.HasExited) {
  $tree = Get-Tree $root.Id
  if ($tree.Count -eq 0) { break }
  $filter = ($tree | ForEach-Object { "IDProcess=$($_.Id)" }) -join ' OR '
  $perf = Get-CimInstance -Query "SELECT IDProcess, WorkingSetPrivate, WorkingSet, PrivateBytes FROM Win32_PerfRawData_PerfProc_Process WHERE $filter"
  $wsp = ($perf | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB
  $ws  = ($perf | Measure-Object WorkingSet -Sum).Sum / 1MB
  $pb  = ($perf | Measure-Object PrivateBytes -Sum).Sum / 1MB

  $elapsed = $prevT.Elapsed.TotalMilliseconds; $prevT.Restart()
  $cpuMs = 0.0
  foreach ($t in $tree) {
    $p = Get-Process -Id $t.Id -ErrorAction SilentlyContinue
    if (-not $p) { continue }
    $now = $p.TotalProcessorTime.TotalMilliseconds
    if ($prevCpu.ContainsKey($t.Id)) { $cpuMs += [math]::Max(0, $now - $prevCpu[$t.Id]) }
    $prevCpu[$t.Id] = $now
  }
  $cpuPct = if ($elapsed -gt 0) { 100.0 * $cpuMs / ($elapsed * $cores) } else { 0 }
  $names = (($tree | Group-Object Name | ForEach-Object { "$($_.Name)x$($_.Count)" }) -join ' ')
  $t_ms = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  $inv = [Globalization.CultureInfo]::InvariantCulture
  [string]::Format($inv, '{0},{1},{2:F1},{3:F1},{4:F1},{5:F2},{6}', $t_ms, $tree.Count, $wsp, $ws, $pb, $cpuPct, $names) |
    Out-File -Append -Encoding utf8 $csv
  Start-Sleep -Milliseconds ([math]::Max(50, $IntervalMs - $prevT.Elapsed.TotalMilliseconds))
}
"exit_code=$($root.ExitCode)"
