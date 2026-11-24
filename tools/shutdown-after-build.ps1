<#
.SYNOPSIS
  Espera o build/testes da Fase 2 terminarem e desliga o computador (pedido do usuário em 24/11/2026).

  "Terminou" = o log tem a linha final "seconds=" OU nenhum cargo.exe/rustc.exe rodando por 3 minutos seguidos
  (cobre o caso de o build ser interrompido sem escrever o log). Depois agenda o desligamento com 2 minutos de aviso.
  Para cancelar o desligamento: shutdown /a
#>
param([string] $Log, [string] $Trace)
$quiet = 0
while ($true) {
  $done = (Test-Path $Log) -and (Select-String -Path $Log -Pattern '^seconds=' -Quiet)
  $busy = Get-Process cargo, rustc -ErrorAction SilentlyContinue
  if ($busy) { $quiet = 0 } else { $quiet++ }
  if ($done -or $quiet -ge 6) { break }
  Start-Sleep -Seconds 30
}
"$(Get-Date -Format s) build terminou (log final: $done); desligando em 120 s" | Out-File -Append -Encoding utf8 $Trace
shutdown.exe /s /t 120 /c "Ponte: compilação terminada. O computador será desligado em 2 minutos. Para cancelar: shutdown /a"
