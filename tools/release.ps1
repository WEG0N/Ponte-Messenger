<#
.SYNOPSIS
  Prepara uma versão do Ponte Messenger para publicar (Fase 14), sem publicar nada.

.DESCRIPTION
  1. Confere a árvore limpa (o pacote de fontes precisa corresponder ao commit) e a versão em CHANGELOG.md.
  2. Compila o instalador NSIS (com o WebView2 embutido) e assina o pacote de atualização com a chave do atualizador
     (%USERPROFILE%\.ponte\updater.key, fora do repositório).
  3. Gera o pacote de fontes da AGPL (tools/source-bundle.ps1).
  4. Monta latest.json (o que o atualizador lê) apontando para as versões publicadas no GitHub.
  5. Junta tudo em target\dist\v<versão> e mostra o comando para publicar (`gh release create`), que fica com você.

  Assinatura de código do Windows: ainda não (ADR 0012/Fase 14). Quando houver certificado, ela entra antes do passo 2
  pela opção bundle.windows.signCommand do Tauri, para a assinatura do atualizador valer sobre o arquivo final.

.EXAMPLE
  powershell -File tools\release.ps1
  powershell -File tools\release.ps1 -AllowDirty   # só para testar o script
#>
param(
  [string] $Repo = 'WEG0N/Ponte-Messenger',
  [string] $Key = (Join-Path $env:USERPROFILE '.ponte\updater.key'),
  [switch] $AllowDirty
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$desktop = Join-Path $root 'apps\desktop'
$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$conf = Get-Content (Join-Path $desktop 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
if ($conf.version -ne $version) { throw "versão diferente: Cargo.toml $version, tauri.conf.json $($conf.version)" }
$log = Get-Content (Join-Path $root 'CHANGELOG.md') -Raw -Encoding UTF8
$m = [regex]::Match($log, "(?ms)^## $([regex]::Escape($version))\b[^\n]*\n(.*?)(?=^## |\z)")
if (-not $m.Success) { throw "CHANGELOG.md não tem a seção ## $version" }
$notes = $m.Groups[1].Value.Trim()
if (-not $AllowDirty -and (git -C $root status --porcelain)) { throw 'há mudanças não commitadas' }
if (-not (Test-Path $Key)) { throw "chave do atualizador não encontrada: $Key" }

# 2. Instalador e pacote de atualização assinado.
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $Key -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''
Push-Location $desktop
try { npx tauri build; if ($LASTEXITCODE) { throw "tauri build falhou ($LASTEXITCODE)" } } finally { Pop-Location; Remove-Item Env:\TAURI_SIGNING_PRIVATE_KEY -ErrorAction SilentlyContinue }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$nsis = Join-Path $target 'release\bundle\nsis'
$setup = Get-ChildItem $nsis -Filter "*_${version}_x64-setup.exe" | Select-Object -First 1
if (-not $setup) { throw "instalador não encontrado em $nsis" }
$sig = Get-Item "$($setup.FullName).sig"

# 3. Pacote de fontes (AGPL).
$out = Join-Path $root "target\dist\v$version"
New-Item -ItemType Directory -Force $out | Out-Null
& (Join-Path $PSScriptRoot 'source-bundle.ps1') -Out $out -AllowDirty:$AllowDirty | Out-Host

# 4. Nomes sem espaço (o GitHub troca espaço por ponto nos anexos) e latest.json.
$asset = "PonteMessenger_${version}_x64-setup.exe"
Copy-Item $setup.FullName (Join-Path $out $asset) -Force
Copy-Item $sig.FullName (Join-Path $out "$asset.sig") -Force
$latest = [ordered]@{
  version = $version
  notes = $notes
  pub_date = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = [ordered]@{
    'windows-x86_64' = [ordered]@{
      signature = (Get-Content $sig.FullName -Raw).Trim()
      url = "https://github.com/$Repo/releases/download/v$version/$asset"
    }
  }
}
# UTF-8 sem BOM: o `Out-File -Encoding utf8` do PowerShell 5.1 põe o BOM, e o leitor de JSON do atualizador o recusa
# (na 0.1.1 isso apareceu como "sem conexão" para quem procurava a atualização).
$utf8 = New-Object System.Text.UTF8Encoding $false
[IO.File]::WriteAllText((Join-Path $out 'latest.json'), ($latest | ConvertTo-Json -Depth 5), $utf8)
[IO.File]::WriteAllText((Join-Path $out 'NOTAS.md'), $notes, $utf8)
$bom = [IO.File]::ReadAllBytes((Join-Path $out 'latest.json'))[0..2] -join ','
if ($bom -eq '239,187,191') { throw 'latest.json saiu com BOM' }
$null = (Get-Content (Join-Path $out 'latest.json') -Raw | ConvertFrom-Json)
$sums = Get-ChildItem $out -File | Where-Object { $_.Name -ne 'SHA256SUMS.txt' } |
  ForEach-Object { "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name }
$sums | Out-File -Encoding ascii (Join-Path $out 'SHA256SUMS.txt')

# Revisão visual: as capturas do último pipeline viram a base da próxima comparação (tools/visual.ps1).
$visual = Join-Path $PSScriptRoot '..\target\visual'
if (Test-Path (Join-Path $visual 'atual')) {
  $pub = Join-Path $visual 'publicada'
  Remove-Item -Recurse -Force $pub -ErrorAction SilentlyContinue
  Copy-Item -Recurse (Join-Path $visual 'atual') $pub
  [IO.File]::WriteAllText((Join-Path $pub 'versao.txt'), $version, $utf8)
}

""
"Versão $version pronta em $out"
"Para publicar (depois de conferir e de o repositório ser público):"
"  gh release create v$version --repo $Repo --title ""Ponte Messenger $version"" --notes-file ""$out\NOTAS.md"" ``"
"    ""$out\$asset"" ""$out\$asset.sig"" ""$out\latest.json"" ""$out\ponte-messenger-$version-src.zip"" ""$out\SHA256SUMS.txt"""
