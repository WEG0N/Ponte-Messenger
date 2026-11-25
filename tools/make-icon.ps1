<#
.SYNOPSIS
  Desenha o ícone do Ponte (a mesma marca de src/ui/Brand.tsx: arco de ponte sobre a água) em PNG 1024×1024.
  Depois: `npx tauri icon <png>` gera todos os tamanhos em src-tauri/icons.
#>
param([Parameter(Mandatory)] [string] $Out, [string] $Accent = '#2f7d4f', [string] $Fg = '#ffffff')
Add-Type -AssemblyName System.Drawing
$size = 1024
$bmp = New-Object Drawing.Bitmap $size, $size
$g = [Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.Clear([Drawing.Color]::Transparent)
$g.ScaleTransform($size / 40.0, $size / 40.0)

function Get-RoundRect([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
  $p = New-Object Drawing.Drawing2D.GraphicsPath
  $d = $r * 2
  $p.AddArc($x, $y, $d, $d, 180, 90); $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
  $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90); $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
  $p.CloseFigure(); $p
}
$bg = New-Object Drawing.SolidBrush ([Drawing.ColorTranslator]::FromHtml($Accent))
$g.FillPath($bg, (Get-RoundRect 0 0 40 40 11))

$fgColor = [Drawing.ColorTranslator]::FromHtml($Fg)
function Get-Pen([float]$w, [int]$alpha = 255) {
  $c = [Drawing.Color]::FromArgb([int]$alpha, [int]$fgColor.R, [int]$fgColor.G, [int]$fgColor.B)
  $pen = [Drawing.Pen]::new($c, [float]$w)
  $pen.StartCap = [Drawing.Drawing2D.LineCap]::Round; $pen.EndCap = [Drawing.Drawing2D.LineCap]::Round
  $pen
}
# Arco: M7 25 c3.5-8 8-12 13-12 s9.5 4 13 12
$g.DrawBezier((Get-Pen 3), 7, 25, 10.5, 17, 15, 13, 20, 13)
$g.DrawBezier((Get-Pen 3), 20, 13, 25, 13, 29.5, 17, 33, 25)
# Pilares
$p2 = Get-Pen 2.2
$g.DrawLine($p2, 13, 18.5, 13, 25); $g.DrawLine($p2, 20, 13, 20, 25); $g.DrawLine($p2, 27, 18.5, 27, 25)
# Água: M8 29.5 c2 1.2 4 1.2 6 0 (repetido)
$wave = New-Object Drawing.Drawing2D.GraphicsPath
for ($i = 0; $i -lt 4; $i++) { $x = 8 + 6 * $i; $wave.AddBezier([float]$x, 29.5, [float]($x + 2), 30.7, [float]($x + 4), 30.7, [float]($x + 6), 29.5) }
$g.DrawPath((Get-Pen 2 179), $wave)

$g.Dispose()
$bmp.Save($Out, [Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
"ícone: $Out"
