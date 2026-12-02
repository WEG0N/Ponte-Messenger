<#
.SYNOPSIS
  Obtém o whatsapp-rust no commit fixado em vendor/WHATSAPP_RUST_REV (ADR 0001), com checkout em LF (ADR 0008),
  verifica que não há código AGPL nem cabeçalhos da Signal Messenger (ADR 0007) e aplica as modificações do Ponte
  guardadas em vendor/patches/*.patch (em ordem de nome).
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$rev = (Get-Content (Join-Path $root 'vendor\WHATSAPP_RUST_REV') -Raw).Trim()
$dst = Join-Path $root 'vendor\whatsapp-rust'
if (-not (Test-Path (Join-Path $dst '.git'))) {
  git -c core.autocrlf=false clone --quiet https://github.com/oxidezap/whatsapp-rust.git $dst
}
git -C $dst config core.autocrlf false
git -C $dst fetch --quiet origin $rev
git -C $dst -c advice.detachedHead=false checkout --quiet --force $rev
$head = (git -C $dst rev-parse HEAD).Trim()
if ($head -ne $rev) { throw "vendor em $head, esperado $rev" }
$bad = git -C $dst grep -l -I -E 'SPDX-License-Identifier: *(AGPL|GPL)|Signal Messenger, LLC' -- '*.rs' '*.toml'
if ($bad) { throw "Proveniência proibida (ADR 0007) em:`n$bad" }
# Modificações do Ponte na biblioteca (ex.: quem está falando nas chamadas em grupo). Elas fazem parte do código
# correspondente ao programa distribuído e entram também no pacote de fontes (tools/source-bundle.ps1).
$patches = Get-ChildItem (Join-Path $root 'vendor\patches') -Filter *.patch -ErrorAction SilentlyContinue | Sort-Object Name
foreach ($p in $patches) {
  git -C $dst apply --whitespace=nowarn $p.FullName
  if ($LASTEXITCODE) { throw "o patch $($p.Name) não se aplica em $rev" }
  Write-Host "patch aplicado: $($p.Name)"
}
Write-Host "whatsapp-rust em $rev, sem AGPL/GPL nem código da Signal, com $(@($patches).Count) patch(es) do Ponte."
exit 0
