<#
.SYNOPSIS
  Gera o pacote de código-fonte correspondente de uma versão (ADR 0012, AGPL-3.0): o repositório no commit atual,
  mais o whatsapp-rust no commit fixado em vendor/WHATSAPP_RUST_REV, com um manifesto de hashes.

.DESCRIPTION
  - Usa só o que está commitado (git archive): mudanças não commitadas não entram, e o script recusa rodar com a
    árvore suja, para o pacote corresponder exatamente ao que foi compilado.
  - Confere que o vendor está no commit fixado e sem código AGPL/GPL nem cabeçalhos da Signal (como o fetch-vendor).
  - Aplica no vendor do pacote as modificações do Ponte (vendor/patches/*.patch), as mesmas da compilação: confere que
    elas estão aplicadas no vendor local e que ele não tem nenhuma outra mudança.
  - Não publica nada: só grava o .zip em -Out.

.EXAMPLE
  powershell -File tools\source-bundle.ps1                     # target\dist\ponte-messenger-<versão>-src.zip
  powershell -File tools\source-bundle.ps1 -AllowDirty         # para testar o script com mudanças locais
#>
param(
  [string] $Out = '',
  [switch] $AllowDirty
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Out) { $Out = Join-Path $root 'target\dist' }

$dirty = git -C $root status --porcelain
if ($dirty -and -not $AllowDirty) { throw "Há mudanças não commitadas; o pacote precisa corresponder a um commit.`n$dirty" }

$commit = (git -C $root rev-parse HEAD).Trim()
$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$rev = (Get-Content (Join-Path $root 'vendor\WHATSAPP_RUST_REV') -Raw).Trim()
$vendor = Join-Path $root 'vendor\whatsapp-rust'
if (-not (Test-Path (Join-Path $vendor '.git'))) { throw 'vendor\whatsapp-rust ausente: rode tools\fetch-vendor.ps1' }
$vhead = (git -C $vendor rev-parse HEAD).Trim()
if ($vhead -ne $rev) { throw "vendor em $vhead, esperado $rev" }
$bad = git -C $vendor grep -l -I -E 'SPDX-License-Identifier: *(AGPL|GPL)|Signal Messenger, LLC' $rev -- '*.rs' '*.toml'
if ($bad) { throw "Proveniência proibida (ADR 0007) em:`n$bad" }
# O executável é compilado com os patches do Ponte: eles precisam estar aplicados no vendor local, e nada além deles.
$patches = @(Get-ChildItem (Join-Path $root 'vendor\patches') -Filter *.patch -ErrorAction SilentlyContinue | Sort-Object Name)
$touched = @()
foreach ($p in $patches) {
  git -C $vendor apply --reverse --check $p.FullName 2>$null
  if ($LASTEXITCODE) { throw "o patch $($p.Name) não está aplicado em vendor\whatsapp-rust: rode tools\fetch-vendor.ps1" }
  $touched += (Select-String -Path $p.FullName -Pattern '^\+\+\+ b/(.+)$' | ForEach-Object { $_.Matches[0].Groups[1].Value })
}
$changed = @(git -C $vendor status --porcelain | ForEach-Object { $_.Substring(3).Trim() })
$extra = @($changed | Where-Object { $touched -notcontains $_ })
if ($extra.Count) { throw "vendor\whatsapp-rust tem mudanças fora dos patches:`n$($extra -join "`n")" }

$name = "ponte-messenger-$version-src"
$stage = Join-Path ([System.IO.Path]::GetTempPath()) "$name-$PID"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
$top = Join-Path $stage $name
New-Item -ItemType Directory -Force (Join-Path $top 'vendor\whatsapp-rust') | Out-Null
try {
  $t1 = Join-Path $stage 'ponte.tar'
  $t2 = Join-Path $stage 'whatsapp-rust.tar'
  git -C $root archive --format=tar -o $t1 $commit
  git -C $vendor archive --format=tar -o $t2 $rev
  # O tar do Windows (o do Git, se vier antes no PATH, não entende caminhos com letra de unidade).
  $tar = Join-Path $env:SystemRoot 'System32\tar.exe'
  & $tar -xf $t1 -C $top
  if ($LASTEXITCODE) { throw "tar falhou ($LASTEXITCODE)" }
  & $tar -xf $t2 -C (Join-Path $top 'vendor\whatsapp-rust')
  if ($LASTEXITCODE) { throw "tar falhou ($LASTEXITCODE)" }
  foreach ($p in $patches) {
    git -C (Join-Path $top 'vendor\whatsapp-rust') apply --whitespace=nowarn $p.FullName
    if ($LASTEXITCODE) { throw "o patch $($p.Name) não se aplica no pacote" }
  }
  if (-not (Test-Path (Join-Path $top 'Cargo.toml')) -or -not (Test-Path (Join-Path $top 'vendor\whatsapp-rust\Cargo.toml'))) { throw 'pacote de fontes incompleto' }
  $h1 = (Get-FileHash -Algorithm SHA256 $t1).Hash.ToLower()
  $h2 = (Get-FileHash -Algorithm SHA256 $t2).Hash.ToLower()
  @"
Ponte Messenger ${version}: código-fonte correspondente completo (ADR 0012, AGPL-3.0)

Ponte Messenger         commit $commit   tar sha256 $h1
whatsapp-rust (vendor)  commit $rev   tar sha256 $h2
                        origem https://github.com/oxidezap/whatsapp-rust
                        com as modificações do Ponte já aplicadas: $(($patches | ForEach-Object { "vendor/patches/$($_.Name)" }) -join ', ')

Licenças: LICENSE (código do Ponte, MIT), LICENSES/AGPL-3.0.txt (programa distribuído) e NOTICE.
Compilar: siga o README.md (pré-requisitos e "cd apps\desktop; npm ci; npx tauri build").
O vendor já está aqui; não é preciso rodar tools\fetch-vendor.ps1.
Os pacotes do npm e do crates.io são baixados na compilação, nas versões fixadas em
apps/desktop/package-lock.json e Cargo.lock.
"@ | Out-File -Encoding utf8 (Join-Path $top 'SOURCE-MANIFEST.txt')
  Remove-Item $t1, $t2
  New-Item -ItemType Directory -Force $Out | Out-Null
  $zip = Join-Path $Out "$name.zip"
  if (Test-Path $zip) { Remove-Item -Force $zip }
  Compress-Archive -Path $top -DestinationPath $zip -CompressionLevel Optimal
  $zh = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
  "$zh  $name.zip" | Out-File -Encoding ascii "$zip.sha256"
  Write-Host "Pacote de fontes: $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 1)) MB, sha256 $zh)"
} finally {
  Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
}
