# Gera os manifestos do winget (pacote WEG0N.PonteMessenger) para uma versão já publicada no GitHub.
#
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File tools/winget.ps1 -Version 0.1.9
# Saída: target/winget/manifests/w/WEG0N/PonteMessenger/<versão>/ (o mesmo caminho do repositório
# microsoft/winget-pkgs). O hash vem do SHA256SUMS.txt da versão e é conferido baixando o instalador.
# Enviar ao winget-pkgs é um passo à parte (pull request), feito só com o OK do dono do repositório.
param(
    [Parameter(Mandatory = $true)][string]$Version
)
$ErrorActionPreference = 'Stop'
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "versão inválida: $Version" }

$root = Split-Path -Parent $PSScriptRoot
$repo = 'WEG0N/Ponte-Messenger'
$id = 'WEG0N.PonteMessenger'
$base = "https://github.com/$repo/releases/download/v$Version"
$exe = "PonteMessenger_${Version}_x64-setup.exe"
$url = "$base/$exe"

$sums = (Invoke-WebRequest -UseBasicParsing "$base/SHA256SUMS.txt").Content
if ($sums -is [byte[]]) { $sums = [Text.Encoding]::UTF8.GetString($sums) }
$line = ($sums -split "`n") | Where-Object { $_ -match [regex]::Escape($exe) } | Select-Object -First 1
if (-not $line) { throw "$exe não está no SHA256SUMS.txt" }
$sha = ($line.Trim() -split '\s+')[0].ToUpper()

# Confere o hash com o instalador publicado.
$tmp = Join-Path ([IO.Path]::GetTempPath()) "ponte-winget-$Version.exe"
Invoke-WebRequest -UseBasicParsing $url -OutFile $tmp
$real = (Get-FileHash -Algorithm SHA256 $tmp).Hash.ToUpper()
Remove-Item $tmp
if ($real -ne $sha) { throw "hash do instalador ($real) diferente do SHA256SUMS.txt ($sha)" }

$out = Join-Path $root "target/winget/manifests/w/WEG0N/PonteMessenger/$Version"
New-Item -ItemType Directory -Force $out | Out-Null
$schema = '1.28.0'
$utf8 = New-Object System.Text.UTF8Encoding($false)
function Write-Manifest($name, $text) {
    [IO.File]::WriteAllText((Join-Path $out $name), ($text -replace "`r`n", "`n"), $utf8)
}

Write-Manifest "$id.yaml" @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.version.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $Version
DefaultLocale: pt-BR
ManifestType: version
ManifestVersion: $schema
"@

Write-Manifest "$id.installer.yaml" @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.installer.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $Version
InstallerType: nullsoft
Scope: user
InstallModes:
  - interactive
  - silent
UpgradeBehavior: install
ReleaseDate: $(Get-Date -Format 'yyyy-MM-dd')
Installers:
  - Architecture: x64
    InstallerUrl: $url
    InstallerSha256: $sha
ManifestType: installer
ManifestVersion: $schema
"@

Write-Manifest "$id.locale.pt-BR.yaml" @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.defaultLocale.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $Version
PackageLocale: pt-BR
Publisher: WEG0N
PublisherUrl: https://github.com/WEG0N
PublisherSupportUrl: https://github.com/$repo/issues
PrivacyUrl: https://github.com/$repo/blob/v$Version/README.md#privacidade-e-seguran%C3%A7a
PackageName: Ponte Messenger
PackageUrl: https://github.com/$repo
License: AGPL-3.0
LicenseUrl: https://github.com/$repo/blob/v$Version/LICENSES/AGPL-3.0.txt
ShortDescription: Cliente desktop independente para WhatsApp no Windows, leve e nativo.
Description: |-
  O Ponte Messenger conecta ao WhatsApp como um aparelho conectado, igual ao WhatsApp Web, com bandeja, avisos com
  resposta direta, atalhos e janelas separadas. Não é um produto oficial do WhatsApp nem da Meta.

  Atenção: o Ponte é um cliente não oficial. Os termos de uso do WhatsApp não preveem clientes de terceiros, e
  existe o risco de a conta ser restringida. Use por sua conta e risco.
Moniker: ponte
Tags:
  - chat
  - mensagens
  - whatsapp
ReleaseNotesUrl: https://github.com/$repo/releases/tag/v$Version
ManifestType: defaultLocale
ManifestVersion: $schema
"@

Write-Manifest "$id.locale.en-US.yaml" @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.locale.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $Version
PackageLocale: en-US
Publisher: WEG0N
PackageName: Ponte Messenger
License: AGPL-3.0
ShortDescription: Independent, lightweight native desktop client for WhatsApp on Windows.
Description: |-
  Ponte Messenger links to WhatsApp as a companion device, like WhatsApp Web, with tray, notifications you can reply
  to, shortcuts and separate windows. It is not an official WhatsApp or Meta product.

  Warning: this is an unofficial client. WhatsApp's terms of service do not provide for third-party clients, and
  using it may put your account at risk of restriction. Use at your own risk.
ReleaseNotesUrl: https://github.com/$repo/releases/tag/v$Version
ManifestType: locale
ManifestVersion: $schema
"@

Write-Output "manifestos em $out (sha256 $sha)"
