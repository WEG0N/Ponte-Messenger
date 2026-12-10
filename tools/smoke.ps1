<#
.SYNOPSIS
  Teste de fumaça do app (critério da Fase 2): abre o Ponte com dados temporários, espera a 1ª pintura,
  mede a memória da árvore inteira de processos (app + WebView2) e verifica o banco cifrado.

.PARAMETER Exe     Caminho do ponte.exe (release).
.PARAMETER MaxMB   Orçamento de memória privada com a janela aberta (padrão 130 MB, ADR 0002).
.PARAMETER Warmup  Abre o app uma vez antes de medir. Numa máquina recém-criada (o CI), a 1ª abertura do WebView2
                   leva segundos a mais (runtime e disco frios) e não diz nada do Ponte; a medida vale da 2ª.
#>
param(
  [Parameter(Mandatory)] [string] $Exe,
  [int] $MaxMB = 130,
  [string] $Engine = 'sim',
  [switch] $Warmup
)
$ErrorActionPreference = 'Stop'
$work = Join-Path ([IO.Path]::GetTempPath()) ("ponte-smoke-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $work | Out-Null
$out = Join-Path $work 'smoke.json'
$run = Join-Path $work 'run'
# O WebView2 do teste fica numa pasta própria (e quente entre rodadas): sem ela, ele usava a do Ponte instalado do
# usuário (%LOCALAPPDATA%\dev.ponte.desktop\EBWebView), gravava ali o localStorage do motor simulado e, com o app do
# usuário aberto, disputava a pasta com ele (1ª pintura de 11 s).
$webview = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\webview-teste'
if ($Warmup) {
  & (Join-Path $PSScriptRoot 'measure-tree.ps1') -Exe $Exe -OutDir (Join-Path $work 'warmup') -IntervalMs 1000 -Env @{
    PONTE_DATA_DIR = (Join-Path $work 'warmup-data'); PONTE_SMOKE_OUT = (Join-Path $work 'warmup.json'); PONTE_ENGINE = $Engine
    WEBVIEW2_USER_DATA_FOLDER = $webview
  } | Out-Null
}
& (Join-Path $PSScriptRoot 'measure-tree.ps1') -Exe $Exe -OutDir $run -IntervalMs 1000 -Env @{
  PONTE_DATA_DIR = (Join-Path $work 'data'); PONTE_SMOKE_OUT = $out; PONTE_ENGINE = $Engine
  WEBVIEW2_USER_DATA_FOLDER = $webview
} | Out-Null

if (-not (Test-Path $out)) { throw "o app não sinalizou a 1ª pintura (sem $out)" }
$smoke = Get-Content $out -Raw | ConvertFrom-Json
$samples = Import-Csv (Join-Path $run 'samples.csv')
$open = $samples | Where-Object { [int]$_.procs -ge 2 }
if (-not $open) { throw 'nenhuma amostra com o WebView aberto' }
$peak = ($open | ForEach-Object { [double]::Parse($_.ws_private_mb, [Globalization.CultureInfo]::InvariantCulture) } | Measure-Object -Maximum).Maximum
$procs = ($open | Select-Object -Last 1).procs
$db = Get-Item (Join-Path $work 'data\app.db')
$head = [IO.File]::ReadAllBytes($db.FullName)[0..14]
$plain = [Text.Encoding]::ASCII.GetString($head) -eq 'SQLite format 3'

"1ª pintura: $($smoke.ui_ready_ms) ms · banco ok: $($smoke.db_ok) · app.db cifrado: $(-not $plain)"
"memória privada com a janela aberta: pico $([math]::Round($peak,1)) MB em $procs processos (orçamento $MaxMB MB)"
$fail = @()
if (-not $smoke.db_ok) { $fail += 'banco não abriu' }
if ($plain) { $fail += 'app.db sem cifra' }
if ($peak -gt $MaxMB) { $fail += "memória acima do orçamento ($([math]::Round($peak,1)) > $MaxMB MB)" }
if ($smoke.ui_ready_ms -gt 3000) { $fail += "1ª pintura lenta ($($smoke.ui_ready_ms) ms)" }
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
if ($fail) { throw ("FUMAÇA FALHOU: " + ($fail -join '; ')) }
'FUMAÇA OK'
