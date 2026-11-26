<#
.SYNOPSIS
  Desenha o ícone do Ponte (a mesma marca de src/ui/Brand.tsx: balão de conversa em forma de "P", com a perna da
  letra como ponta do balão) em PNG 1024×1024.
  Depois: `npx tauri icon <png>` gera todos os tamanhos em src-tauri/icons.
#>
param([Parameter(Mandatory)] [string] $Out, [string] $Accent = '#2f7d4f', [string] $Fg = '#ffffff')
Add-Type -AssemblyName System.Drawing
$size = 1024
$bmp = New-Object Drawing.Bitmap $size, $size
$g = [Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.PixelOffsetMode = [Drawing.Drawing2D.PixelOffsetMode]::HighQuality
$g.Clear([Drawing.Color]::Transparent)
$g.ScaleTransform($size / 40.0, $size / 40.0)

function Get-RoundRect([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
  $p = New-Object Drawing.Drawing2D.GraphicsPath
  $d = $r * 2
  $p.AddArc($x, $y, $d, $d, 180, 90); $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
  $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90); $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
  $p.CloseFigure(); $p
}
$g.FillPath((New-Object Drawing.SolidBrush ([Drawing.ColorTranslator]::FromHtml($Accent))), (Get-RoundRect 0 0 40 40 11))

# O "P" (mesmo desenho do SVG): M14 8 H21 A8 8 0 0 1 21 24 H17 V31.5 L10.5 34 L12 30.5 V10 A2 2 0 0 1 14 8 Z,
# com o miolo vazado: M17 12.5 H21 A3.5 3.5 0 0 1 21 19.5 H17 Z (preenchimento alternado).
$p = New-Object Drawing.Drawing2D.GraphicsPath ([Drawing.Drawing2D.FillMode]::Alternate)
$p.StartFigure()
$p.AddLine([float]14, [float]8, [float]21, [float]8)
$p.AddArc([float]13, [float]8, [float]16, [float]16, [float]270, [float]180)   # bojo: centro (21,16), raio 8
$p.AddLine([float]21, [float]24, [float]17, [float]24)
$p.AddLine([float]17, [float]24, [float]17, [float]31.5)
$p.AddLine([float]17, [float]31.5, [float]10.5, [float]34)
$p.AddLine([float]10.5, [float]34, [float]12, [float]30.5)
$p.AddLine([float]12, [float]30.5, [float]12, [float]10)
$p.AddArc([float]12, [float]8, [float]4, [float]4, [float]180, [float]90)       # canto: raio 2
$p.CloseFigure()
$p.StartFigure()
$p.AddLine([float]17, [float]12.5, [float]21, [float]12.5)
$p.AddArc([float]17.5, [float]12.5, [float]7, [float]7, [float]270, [float]180) # miolo: centro (21,16), raio 3,5
$p.AddLine([float]21, [float]19.5, [float]17, [float]19.5)
$p.CloseFigure()
$g.FillPath((New-Object Drawing.SolidBrush ([Drawing.ColorTranslator]::FromHtml($Fg))), $p)

$g.Dispose()
$bmp.Save($Out, [Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
"ícone: $Out"
