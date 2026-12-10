<#
.SYNOPSIS
  Revisão visual automática (rodada 0.1.11): abre o Ponte com o motor simulado em tema claro e escuro, deixa a
  interface percorrer as telas principais e compara as fotos com as da última versão publicada.

.DESCRIPTION
  As fotos são tiradas pelo próprio WebView2 (src-tauri/src/snapshots.rs): só a janela do Ponte, sem mexer no mouse
  e sem fotografar a tela. Ficam em target\visual\atual; a base é target\visual\publicada, que o release.ps1
  atualiza ao montar uma versão. O relatório (target\visual\relatorio.html) mostra lado a lado o antes, o depois e
  os pontos que mudaram.

  Falha (código 1) só se a captura não sair ou se uma tela vier vazia, de uma cor só. Diferença em relação à
  versão anterior não falha: vira aviso no resumo, para eu conferir no relatório.

.PARAMETER Exe        Caminho do ponte.exe (release).
.PARAMETER Looks      Paleta:tema de cada rodada.
.PARAMETER WarnPct    Porcentagem de pontos mudados que gera aviso.
#>
param(
  [Parameter(Mandatory)] [string] $Exe,
  [string[]] $Looks = @('salvia:light', 'salvia:dark', 'classico:light', 'classico:dark'),
  [double] $WarnPct = 1.0,
  [string] $Root = ''
)
$ErrorActionPreference = 'Stop'
# No PowerShell 5.1 o $PSScriptRoot ainda está vazio nos valores padrão do param.
if (-not $Root) { $Root = Join-Path $PSScriptRoot '..\target\visual' }
New-Item -ItemType Directory -Force $Root | Out-Null
$Root = (Resolve-Path $Root).Path
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class VisualDiff {
  static byte[] Pixels(Bitmap b, out int stride) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    stride = d.Stride;
    var px = new byte[d.Stride * b.Height];
    Marshal.Copy(d.Scan0, px, 0, px.Length);
    b.UnlockBits(d);
    return px;
  }
  // Pontos (em %) com diferença acima de `tol` em algum canal; grava a imagem da diferença (mudanças em vermelho
  // sobre o "depois" esmaecido). Tamanhos diferentes contam como 100%.
  public static double Compare(string before, string after, string diffOut, int tol) {
    using (var a = new Bitmap(before)) using (var b = new Bitmap(after)) {
      if (a.Width != b.Width || a.Height != b.Height) return 100.0;
      int sa, sb;
      var pa = Pixels(a, out sa);
      var pb = Pixels(b, out sb);
      long changed = 0;
      using (var o = new Bitmap(b.Width, b.Height, PixelFormat.Format32bppArgb)) {
        var d = o.LockBits(new Rectangle(0, 0, o.Width, o.Height), ImageLockMode.WriteOnly, PixelFormat.Format32bppArgb);
        var po = new byte[d.Stride * o.Height];
        for (int y = 0; y < b.Height; y++) {
          for (int x = 0; x < b.Width; x++) {
            int i = y * sa + x * 4, j = y * sb + x * 4, k = y * d.Stride + x * 4;
            bool diff = Math.Abs(pa[i] - pb[j]) > tol || Math.Abs(pa[i + 1] - pb[j + 1]) > tol || Math.Abs(pa[i + 2] - pb[j + 2]) > tol;
            if (diff) { changed++; po[k] = 0; po[k + 1] = 0; po[k + 2] = 255; }
            else { po[k] = (byte)(pb[j] / 3 + 170); po[k + 1] = (byte)(pb[j + 1] / 3 + 170); po[k + 2] = (byte)(pb[j + 2] / 3 + 170); }
            po[k + 3] = 255;
          }
        }
        Marshal.Copy(po, 0, d.Scan0, po.Length);
        o.UnlockBits(d);
        o.Save(diffOut, ImageFormat.Png);
      }
      return 100.0 * changed / ((long)b.Width * b.Height);
    }
  }
  // Tela "vazia": quase todos os pontos com a mesma cor (falha de pintura).
  public static bool Blank(string path) {
    using (var b = new Bitmap(path)) {
      int s;
      var p = Pixels(b, out s);
      int r0 = p[2], g0 = p[1], b0 = p[0];
      long same = 0, n = 0;
      for (int y = 0; y < b.Height; y += 4) for (int x = 0; x < b.Width; x += 4) {
        int i = y * s + x * 4; n++;
        if (Math.Abs(p[i + 2] - r0) < 8 && Math.Abs(p[i + 1] - g0) < 8 && Math.Abs(p[i] - b0) < 8) same++;
      }
      return same > n * 0.98;
    }
  }
}
'@

$atual = Join-Path $Root 'atual'
$base = Join-Path $Root 'publicada'
$diffDir = Join-Path $Root 'diferencas'
Remove-Item -Recurse -Force $atual, $diffDir -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $atual, $diffDir | Out-Null

$fail = @()
foreach ($look in $Looks) {
  $name = $look -replace ':', '-'
  $out = Join-Path $atual $name
  $data = Join-Path ([IO.Path]::GetTempPath()) ("ponte-visual-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
  $psi = New-Object Diagnostics.ProcessStartInfo $Exe
  $psi.UseShellExecute = $false
  $psi.EnvironmentVariables['PONTE_ENGINE'] = 'sim'
  $psi.EnvironmentVariables['PONTE_DATA_DIR'] = $data
  $psi.EnvironmentVariables['PONTE_APPEARANCE'] = $look
  $psi.EnvironmentVariables['PONTE_SNAPSHOT_DIR'] = $out
  # Pasta própria do WebView2, fora da do Ponte instalado do usuário (ver tools/smoke.ps1).
  $psi.EnvironmentVariables['WEBVIEW2_USER_DATA_FOLDER'] = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\webview-teste'
  $p = [Diagnostics.Process]::Start($psi)
  if (-not $p.WaitForExit(90000)) {
    $p.Kill()
    $fail += "$name`: o app não terminou as capturas em 90 s"
  }
  Remove-Item -Recurse -Force $data -ErrorAction SilentlyContinue
  $fim = Join-Path $out 'fim.json'
  if (-not (Test-Path $fim)) { $fail += "$name`: sem fim.json"; continue }
  $f = Get-Content $fim -Raw | ConvertFrom-Json
  if (-not $f.ok) { $fail += "$name`: $($f.erro)" }
  Get-ChildItem $out -Filter *.png | ForEach-Object {
    if ([VisualDiff]::Blank($_.FullName)) { $fail += "$name/$($_.Name): tela vazia" }
  }
}

# Comparação com a versão publicada anterior.
$rows = @()
$warn = @()
$baseVersion = if (Test-Path (Join-Path $base 'versao.txt')) { (Get-Content (Join-Path $base 'versao.txt') -Raw).Trim() } else { $null }
Get-ChildItem $atual -Recurse -Filter *.png | ForEach-Object {
  $rel = $_.FullName.Substring($atual.Length + 1)
  $old = Join-Path $base $rel
  $flat = $rel -replace '[\\/]', '_'
  if (Test-Path $old) {
    $pct = [VisualDiff]::Compare($old, $_.FullName, (Join-Path $diffDir $flat), 24)
    if ($pct -gt $WarnPct) { $warn += ('{0}: {1:N1}% mudou' -f $rel, $pct) }
    $rows += [pscustomobject]@{ rel = $rel; flat = $flat; pct = $pct; old = $true }
  } else {
    $rows += [pscustomobject]@{ rel = $rel; flat = $flat; pct = $null; old = $false }
  }
}

# Relatório HTML (abre direto no navegador; caminhos relativos a target\visual).
$h = New-Object Text.StringBuilder
[void]$h.Append('<!doctype html><meta charset="utf-8"><title>Revisão visual</title><style>body{font:14px system-ui;margin:24px}h2{margin:28px 0 8px}.g{display:grid;grid-template-columns:repeat(3,1fr);gap:8px}img{width:100%;border:1px solid #ccc}.w{color:#b00}</style>')
[void]$h.Append("<h1>Revisão visual</h1><p>Base: $(if ($baseVersion) { "versão $baseVersion" } else { 'nenhuma ainda (esta rodada vira a base quando a versão for montada)' }).</p>")
foreach ($r in $rows) {
  $label = if ($null -eq $r.pct) { 'sem base' } else { '{0:N2}% mudou' -f $r.pct }
  $cls = if ($r.pct -gt $WarnPct) { ' class="w"' } else { '' }
  $relUrl = $r.rel -replace '\\', '/'
  [void]$h.Append("<h2$cls>$relUrl — $label</h2><div class=g>")
  if ($r.old) { [void]$h.Append("<img src=""publicada/$relUrl"" title=antes><img src=""atual/$relUrl"" title=depois><img src=""diferencas/$($r.flat)"" title=diferença>") }
  else { [void]$h.Append("<img src=""atual/$relUrl"" title=depois>") }
  [void]$h.Append('</div>')
}
[IO.File]::WriteAllText((Join-Path $Root 'relatorio.html'), $h.ToString(), (New-Object Text.UTF8Encoding $false))

"capturas: $($rows.Count) telas em $($Looks.Count) aparências · base: $(if ($baseVersion) { $baseVersion } else { 'nenhuma' })"
foreach ($w in $warn) { "AVISO: $w" }
"relatório: $(Join-Path (Resolve-Path $Root) 'relatorio.html')"
if ($rows.Count -eq 0) { $fail += 'nenhuma captura' }
if ($fail) { throw ("VISUAL FALHOU: " + ($fail -join '; ')) }
'VISUAL OK'
