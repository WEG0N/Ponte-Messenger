# Ponte

Cliente desktop independente para WhatsApp no Windows, com núcleo em Rust e interface Tauri 2 + React.
**Não é um produto oficial do WhatsApp nem da Meta.** Uso pessoal e privado (ADR 0007).

Estado: **Fase 2 — Fundação.** A arquitetura definitiva foi aprovada em 23/11/2026.

## Documentos

- [Arquitetura definitiva](docs/03-arquitetura-definitiva.md) e [ADRs](docs/adr/README.md)
- [Matriz de paridade funcional](docs/02-matriz-paridade.md)
- [Análise técnica inicial](docs/01-analise-tecnica.md) (histórico)
- [Protótipos da Fase 1 e relatórios](spikes/README.md)

## Estrutura

```
crates/
  core-domain/     tipos de domínio, sem IO (identidades, estado de conexão, eventos)
  telemetry/       logs com redação obrigatória de dados pessoais
  security/        chave mestra protegida por DPAPI, derivação de subchaves (HKDF)
  store/           app.db cifrado (SQLCipher): validação rápida de chave, migrações
  wa-adapter/      trait WaEngine (camada anti-corrupção) e protocol.db cifrado
  wa-engine-sim/   motor simulado para testes e desenvolvimento sem conta real
apps/desktop/      app Tauri 2 (src-tauri/) + React (src/)
tools/             dev-env, fetch-vendor, smoke, measure-tree
vendor/            whatsapp-rust no commit de vendor/WHATSAPP_RUST_REV (obtido por tools/fetch-vendor.ps1)
spikes/            protótipos descartáveis da Fase 1
```

## Desenvolvimento (Windows)

Pré-requisitos: Visual Studio Build Tools 18 (MSVC + Windows SDK), Rust via rustup, Node.js 24, Strawberry Perl
(portátil em `tools/strawberry-perl/` ou instalado), WebView2 Runtime.

```powershell
. .\tools\dev-env.ps1
```

```powershell
.\tools\fetch-vendor.ps1
```

```powershell
cargo test --workspace
```

```powershell
cd apps\desktop; npm ci; npm test; npx tauri build --no-bundle
```

```powershell
.\tools\smoke.ps1 -Exe "$env:CARGO_TARGET_DIR\release\ponte.exe"
```

Para rodar com o motor simulado (sem conectar ao WhatsApp): `$env:PONTE_ENGINE = 'sim'` antes de abrir o app.
A interface indica sempre quando o motor é o simulado.

## Licença

Código do Ponte Messenger: [MIT](LICENSE). O programa distribuído, com todas as dependências, é oferecido nos termos
da [AGPL-3.0](LICENSES/AGPL-3.0.txt), com o código-fonte completo de cada versão (`tools/source-bundle.ps1`). O
motivo é a cadeia criptográfica do whatsapp-rust: veja o [NOTICE](NOTICE) e o
[ADR 0012](docs/adr/0012-distribuicao-agpl-com-codigo-fonte.md).

O Ponte Messenger é um cliente independente. Não é um produto oficial do WhatsApp nem da Meta.
