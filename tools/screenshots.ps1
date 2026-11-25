<#
.SYNOPSIS
  Capturas de tela para revisão visual: abre o Ponte com o motor simulado (conversas fictícias) em cada
  paleta e tema, abre a primeira conversa e salva a janela em PNG.

.NOTES
  A janela aparece na tela e o cursor é movido para clicar na primeira conversa. Nada é enviado ao WhatsApp.
#>
param(
  [Parameter(Mandatory)] [string] $Exe,
  [string] $OutDir = (Join-Path $PSScriptRoot '..\docs\visual'),
  [string[]] $Looks = @('floresta:light', 'floresta:dark', 'salvia:light', 'salvia:dark', 'esmeralda:light', 'esmeralda:dark'),
  [int] $Width = 1180,
  [int] $Height = 760
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int s);
}
'@
[W]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force $OutDir | Out-Null

foreach ($look in $Looks) {
  $data = Join-Path ([IO.Path]::GetTempPath()) ("ponte-shot-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
  $psi = New-Object Diagnostics.ProcessStartInfo $Exe
  $psi.UseShellExecute = $false
  $psi.EnvironmentVariables['PONTE_ENGINE'] = 'sim'
  $psi.EnvironmentVariables['PONTE_DATA_DIR'] = $data
  $psi.EnvironmentVariables['PONTE_APPEARANCE'] = $look
  $p = [Diagnostics.Process]::Start($psi)
  try {
    $h = [IntPtr]::Zero
    for ($i = 0; $i -lt 60 -and $h -eq [IntPtr]::Zero; $i++) {
      Start-Sleep -Milliseconds 250
      $p.Refresh()
      $h = $p.MainWindowHandle
    }
    if ($h -eq [IntPtr]::Zero) { throw "janela não apareceu ($look)" }
    $scale = [W]::GetDpiForWindow($h) / 96.0
    [W]::SetWindowPos($h, [IntPtr]::Zero, 60, 40, [int]($Width * $scale), [int]($Height * $scale), 0x0040) | Out-Null
    [W]::SetForegroundWindow($h) | Out-Null
    Start-Sleep -Seconds 4   # sincronização simulada e 1ª pintura
    # Segurança: só clica e fotografa se o Ponte Messenger estiver mesmo em primeiro plano. Se o Windows não deixou
    # (o usuário está usando outro programa), não toca em nada nem fotografa a tela de outro app.
    if ([W]::GetForegroundWindow() -ne $h) {
      Write-Warning "a janela do Ponte Messenger não está em primeiro plano ($look); captura cancelada"
      continue
    }

    # Clica na primeira conversa: barra de ícones (68 px) + meio da lista; abaixo do aviso do motor simulado,
    # do cabeçalho da lista e da linha "Arquivadas".
    $r = New-Object W+RECT
    [W]::DwmGetWindowAttribute($h, 9, [ref]$r, 16) | Out-Null   # DWMWA_EXTENDED_FRAME_BOUNDS
    $titleBar = 32 * $scale
    $x = [int]($r.L + (68 + 160) * $scale)
    $y = [int]($r.T + $titleBar + 318 * $scale)
    [W]::SetCursorPos($x, $y) | Out-Null
    [W]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    [W]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    [W]::SetCursorPos($r.R + 40, $r.B + 40) | Out-Null       # tira o cursor de cima
    Start-Sleep -Milliseconds 1500

    [W]::DwmGetWindowAttribute($h, 9, [ref]$r, 16) | Out-Null
    $w = $r.R - $r.L; $hgt = $r.B - $r.T
    $bmp = New-Object Drawing.Bitmap $w, $hgt
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
    $file = Join-Path $OutDir ("ponte-" + $look.Replace(':', '-') + ".png")
    $bmp.Save($file, [Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
    "salvo: $file"
  } finally {
    if (-not $p.HasExited) { $p.Kill(); $p.WaitForExit(5000) | Out-Null }
    Start-Sleep -Milliseconds 500
    Remove-Item -Recurse -Force $data -ErrorAction SilentlyContinue
  }
}
