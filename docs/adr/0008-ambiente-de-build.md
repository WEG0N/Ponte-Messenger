# ADR 0008 — Ambiente de build

**Status:** Aceito · **Data:** 23/11/2026 · **Evidências:** [S1](../../spikes/relatorios/S1-build-windows.md), [S4](../../spikes/relatorios/S4-sqlcipher.md), [S5](../../spikes/relatorios/S5-orcamento-ram.md)

## Contexto

Os protótipos revelaram exigências de ambiente que, se não forem fixadas, quebram o build. Entre elas: perfil de usuário com acentos,
Perl nativo para o OpenSSL, CMake para a libopus, frontend não embutido sem `custom-protocol` e deadlock de travas do cargo entre builds paralelos.

## Decisão

1. **Toolchain fixada:** Rust 1.100.0 (`x86_64-pc-windows-msvc`) em `rust-toolchain.toml`, a mesma da biblioteca. Usar MSVC (VS Build Tools 18) e Windows SDK 10.0.26100.
2. **Ferramentas:** CMake (o do VS Build Tools) e **Strawberry Perl** (portátil em `tools/` localmente; nos runners do GitHub, o já instalado).
3. **Diretório de saída só com caracteres ASCII** (`CARGO_TARGET_DIR`). Nesta máquina: o nome curto 8.3 `C:\Users\<NOME~1>\…`.
   O build script do `openssl-sys` falha com caminhos em CP-1252 (`FromUtf8Error`).
4. **Um único workspace Cargo** para o produto, com um build por vez. Builds paralelos em diretórios diferentes já travaram o cache de pacotes do cargo.
5. **Cache do OpenSSL no CI** (o build dele leva ~30 min). Ele é compilado **uma vez por perfil**: testes (`debug`) e
   `release` não compartilham artefatos, como se viu na Fase 2. O cache do CI guarda os dois perfis.
   Alternativa: OpenSSL pré-compilado do vcpkg.
6. **Checkout em LF** (`core.autocrlf=false`), e `.gitattributes` com `* text=auto eol=lf` para fontes e fixtures.
7. **Perfil release** com LTO e `custom-protocol`. O CI gera o instalador desde a Fase 2.
8. CI em **runner Windows**. Também roda a suíte da biblioteca a cada atualização do vendor (ADR 0001) e os benchmarks de memória (ADR 0002).

## Consequências

- Builds reproduzíveis nesta máquina e no CI.
- Os passos de ambiente ficam documentados em `spikes/README.md` e, na Fase 2, num script `tools/dev-env.ps1`.
