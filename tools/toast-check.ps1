<#
.SYNOPSIS
  Prova do aviso do Windows (Fase 7): abre o Ponte Messenger minimizado na bandeja com o motor simulado, espera
  chegar a mensagem fictícia do roteiro "incoming" e fotografa o canto da tela onde o aviso aparece. Mede também a
  memória com o app só na bandeja.
#>
param(
  [Parameter(Mandatory)] [string] $Exe,
  [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$data = Join-Path ([IO.Path]::GetTempPath()) ("ponte-toast-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$psi = New-Object Diagnostics.ProcessStartInfo $Exe
$psi.Arguments = '--minimized'
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['PONTE_ENGINE'] = 'sim'
$psi.EnvironmentVariables['PONTE_SIM_SCRIPT'] = 'incoming'
$psi.EnvironmentVariables['PONTE_DATA_DIR'] = $data
$psi.EnvironmentVariables['PONTE_APPEARANCE'] = 'salvia:light'
$p = [Diagnostics.Process]::Start($psi)
try {
  Start-Sleep -Seconds 7   # conecta, sincroniza e, aos 4 s, chega a mensagem
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $w = 480; $h = 260
  $bmp = New-Object Drawing.Bitmap $w, $h
  $g = [Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Right - $w, $b.Bottom - $h - 40, 0, 0, $bmp.Size)
  $bmp.Save($Out, [Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
  # Memória do app só na bandeja (sem WebView).
  $ids = @($p.Id) + (Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)" | ForEach-Object ProcessId)
  $mb = (Get-Process -Id $ids -ErrorAction SilentlyContinue | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB
  "processos: $($ids.Count); memória privada na bandeja: {0:N1} MB" -f $mb
  "captura: $Out"
} finally {
  if (-not $p.HasExited) { $p.Kill(); $p.WaitForExit(5000) | Out-Null }
  Remove-Item -Recurse -Force $data -ErrorAction SilentlyContinue
}
