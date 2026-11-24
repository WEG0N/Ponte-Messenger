<#
.SYNOPSIS
  Prepara o ambiente de build do Ponte nesta máquina (ADR 0008). Use com "dot-source":
    . .\tools\dev-env.ps1
#>
$root = Split-Path -Parent $PSScriptRoot
$vsCmake = 'C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin'
$perl = Join-Path $root 'tools\strawberry-perl\perl\bin'
foreach ($p in @("$env:USERPROFILE\.cargo\bin", $vsCmake, $perl)) {
  if ((Test-Path $p) -and -not ($env:PATH -split ';' -contains $p)) { $env:PATH = "$p;$env:PATH" }
}
# Diretório de saída só com ASCII: o build do openssl-sys falha com acentos no caminho (FromUtf8Error).
$short = (New-Object -ComObject Scripting.FileSystemObject).GetFolder($root).ShortPath
$env:CARGO_TARGET_DIR = Join-Path $short 'target'
Write-Host "CARGO_TARGET_DIR = $env:CARGO_TARGET_DIR"
foreach ($t in 'cargo', 'cmake', 'perl', 'node') {
  $c = Get-Command $t -ErrorAction SilentlyContinue
  Write-Host ("{0,-6} {1}" -f $t, $(if ($c) { $c.Source } else { 'NÃO ENCONTRADO' }))
}
