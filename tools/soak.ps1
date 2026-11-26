<#
.SYNOPSIS
  Longa duração e recuperação de falhas (Fase 13): roda o Ponte com o motor simulado recebendo mensagens sem parar
  (com quedas e reconexões), mede a memória da árvore de processos e, de tempos em tempos, mata o app à força e
  confere que ele reabre com o banco íntegro sobre os mesmos dados.

.DESCRIPTION
  - Dados temporários próprios; nada vai para o WhatsApp.
  - Avisos do Windows desligados (preferences.json no diretório de dados de teste), para não encher a tela.
  - Por padrão, roda só na bandeja (--minimized). Com -Window, a janela fica aberta (mede a interface também).
  - Saída: samples.csv (memória e CPU a cada -SampleSec) e summary.json, com a memória no início e no fim, o pico,
    as recuperações e o veredito.

.EXAMPLE
  powershell -File tools\soak.ps1 -Exe target\release\ponte.exe -Minutes 20 -CrashEveryMin 5
  powershell -File tools\soak.ps1 -Exe target\release\ponte.exe -Minutes 10080 -CrashEveryMin 360   # 7 dias
#>
param(
  [Parameter(Mandatory)] [string] $Exe,
  [double] $Minutes = 20,
  [double] $CrashEveryMin = 5,
  [int] $IntervalMs = 500,
  [int] $SampleSec = 30,
  [switch] $Window,
  [string] $OutDir = '',
  [double] $MaxGrowthMB = 25
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
if (-not $OutDir) { $OutDir = Join-Path ([IO.Path]::GetTempPath()) ("ponte-soak-" + (Get-Date -Format 'yyyyMMdd-HHmmss')) }
$data = Join-Path $OutDir 'data'
New-Item -ItemType Directory -Force $data | Out-Null
'{"notify_messages":false,"notify_groups":false,"notify_calls":false}' | Out-File -Encoding ascii (Join-Path $data 'preferences.json')
$csv = Join-Path $OutDir 'samples.csv'
't_min,run,procs,ws_private_mb,private_mb,cpu_pct' | Out-File -Encoding utf8 $csv
$inv = [Globalization.CultureInfo]::InvariantCulture
$cores = [Environment]::ProcessorCount

function Start-Ponte([hashtable] $envs, [string[]] $args2) {
  $psi = New-Object Diagnostics.ProcessStartInfo $Exe
  $psi.UseShellExecute = $false
  foreach ($k in $envs.Keys) { $psi.EnvironmentVariables[$k] = $envs[$k] }
  $psi.Arguments = ($args2 -join ' ')
  [Diagnostics.Process]::Start($psi)
}

function Get-TreeIds([int] $rootPid) {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId
  $kids = @{}
  foreach ($p in $all) {
    $id = [int]$p.ProcessId; $parent = [int]$p.ParentProcessId
    if ($id -eq $parent) { continue }
    if (-not $kids.ContainsKey($parent)) { $kids[$parent] = [Collections.Generic.List[int]]::new() }
    $kids[$parent].Add($id)
  }
  $out = [Collections.Generic.List[int]]::new(); $q = [Collections.Generic.Queue[int]]::new(); $q.Enqueue($rootPid)
  while ($q.Count) { $id = $q.Dequeue(); if ($out.Contains($id)) { continue }; $out.Add($id); if ($kids.ContainsKey($id)) { foreach ($k in $kids[$id]) { $q.Enqueue($k) } } }
  , $out
}

function Stop-Tree([int] $rootPid) {
  foreach ($id in (Get-TreeIds $rootPid)) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
}

$soakEnv = @{ PONTE_ENGINE = 'sim'; PONTE_SIM_SCRIPT = 'soak'; PONTE_SOAK_MS = "$IntervalMs"; PONTE_DATA_DIR = $data }
$launchArgs = if ($Window) { @() } else { @('--minimized') }
$start = Get-Date
$end = $start.AddMinutes($Minutes)
$run = 1
$recoveries = [Collections.Generic.List[object]]::new()
$p = Start-Ponte $soakEnv $launchArgs
$nextCrash = if ($CrashEveryMin -gt 0) { $start.AddMinutes($CrashEveryMin) } else { [datetime]::MaxValue }
$prevCpu = @{}; $sw = [Diagnostics.Stopwatch]::StartNew()
$failures = [Collections.Generic.List[string]]::new()

while ((Get-Date) -lt $end) {
  Start-Sleep -Seconds $SampleSec
  if ($p.HasExited) { $failures.Add("o app saiu sozinho na rodada $run (código $($p.ExitCode))"); break }
  $ids = Get-TreeIds $p.Id
  $filter = ($ids | ForEach-Object { "IDProcess=$_" }) -join ' OR '
  $perf = Get-CimInstance -Query "SELECT IDProcess, WorkingSetPrivate, PrivateBytes FROM Win32_PerfRawData_PerfProc_Process WHERE $filter"
  $wsp = ($perf | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB
  $pb = ($perf | Measure-Object PrivateBytes -Sum).Sum / 1MB
  $el = $sw.Elapsed.TotalMilliseconds; $sw.Restart(); $cpuMs = 0.0
  foreach ($id in $ids) {
    $q = Get-Process -Id $id -ErrorAction SilentlyContinue
    if (-not $q) { continue }
    $now = $q.TotalProcessorTime.TotalMilliseconds
    if ($prevCpu.ContainsKey($id)) { $cpuMs += [math]::Max(0, $now - $prevCpu[$id]) }
    $prevCpu[$id] = $now
  }
  $cpu = if ($el -gt 0) { 100.0 * $cpuMs / ($el * $cores) } else { 0 }
  $tmin = ((Get-Date) - $start).TotalMinutes
  [string]::Format($inv, '{0:F2},{1},{2},{3:F1},{4:F1},{5:F2}', $tmin, $run, $ids.Count, $wsp, $pb, $cpu) | Out-File -Append -Encoding utf8 $csv

  if ((Get-Date) -ge $nextCrash -and (Get-Date) -lt $end) {
    # Falha simulada: mata tudo à força, no meio do tráfego.
    Stop-Tree $p.Id
    Start-Sleep -Seconds 2
    # Reabre sobre os mesmos dados e confere o banco (modo de fumaça: grava o resultado e fecha sozinho).
    $check = Join-Path $OutDir "recuperacao-$run.json"
    $c = Start-Ponte @{ PONTE_ENGINE = 'sim'; PONTE_SIM_SCRIPT = 'empty'; PONTE_DATA_DIR = $data; PONTE_SMOKE_OUT = $check } @()
    $t0 = Get-Date
    while (-not (Test-Path $check) -and ((Get-Date) - $t0).TotalSeconds -lt 60) { Start-Sleep -Milliseconds 500 }
    $ok = $false; $ms = $null
    if (Test-Path $check) { $j = Get-Content $check -Raw | ConvertFrom-Json; $ok = [bool]$j.db_ok; $ms = $j.ui_ready_ms }
    $recoveries.Add([pscustomobject]@{ run = $run; db_ok = $ok; ui_ready_ms = $ms })
    if (-not $ok) { $failures.Add("depois da falha $run o banco não abriu") }
    if (-not $c.WaitForExit(30000)) { Stop-Tree $c.Id }
    $run++
    $p = Start-Ponte $soakEnv $launchArgs
    $prevCpu = @{}; $sw.Restart()
    $nextCrash = (Get-Date).AddMinutes($CrashEveryMin)
  }
}
if (-not $p.HasExited) { Stop-Tree $p.Id }

$rows = Import-Csv $csv
$byRun = $rows | Group-Object run
# Crescimento: dentro da rodada mais longa, a média do último quarto menos a do primeiro quarto (depois de aquecer).
$longest = $byRun | Sort-Object Count -Descending | Select-Object -First 1
$growth = $null
if ($longest -and $longest.Count -ge 8) {
  $vals = $longest.Group | ForEach-Object { [double]::Parse($_.ws_private_mb, $inv) }
  $k = [math]::Floor($vals.Count / 4)
  $first = ($vals[1..$k] | Measure-Object -Average).Average
  $last = ($vals[($vals.Count - $k)..($vals.Count - 1)] | Measure-Object -Average).Average
  $growth = [math]::Round($last - $first, 1)
  if ($growth -gt $MaxGrowthMB) { $failures.Add("memória cresceu $growth MB numa rodada (limite $MaxGrowthMB MB)") }
}
$all = $rows | ForEach-Object { [double]::Parse($_.ws_private_mb, $inv) }
$summary = [ordered]@{
  minutes = [math]::Round(((Get-Date) - $start).TotalMinutes, 1)
  window = [bool]$Window
  interval_ms = $IntervalMs
  samples = $rows.Count
  ws_private_mb_min = [math]::Round(($all | Measure-Object -Minimum).Minimum, 1)
  ws_private_mb_max = [math]::Round(($all | Measure-Object -Maximum).Maximum, 1)
  growth_in_longest_run_mb = $growth
  recoveries = $recoveries
  failures = $failures
  ok = ($failures.Count -eq 0)
}
$summary | ConvertTo-Json -Depth 4 | Out-File -Encoding utf8 (Join-Path $OutDir 'summary.json')
"longa duração: $($summary.minutes) min, memória privada $($summary.ws_private_mb_min)–$($summary.ws_private_mb_max) MB, crescimento na rodada mais longa: $growth MB, recuperações: $($recoveries.Count) (banco ok em todas: $(-not ($recoveries | Where-Object { -not $_.db_ok })))"
if ($failures.Count) { "FALHAS: " + ($failures -join '; ') } else { 'LONGA DURAÇÃO OK' }
"resultados em $OutDir"
