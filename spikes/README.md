# Ponte — Fase 1: protótipos de viabilidade

Código descartável da Fase 1. **Não é o produto.** Cada protótipo responde a uma pergunta de viabilidade e gera um
relatório com evidências em [`relatorios/`](relatorios/).

| Protótipo | Situação | Pasta | Relatório |
|---|---|---|---|
| S1 — whatsapp-rust (com `voip`) no Windows/MSVC | ✅ viável: 7 834 testes ok, 10 falhas analisadas | `s1/` (logs) + `../vendor/whatsapp-rust` | [S1](relatorios/S1-build-windows.md) |
| S2 — conta de homologação e mensagens | ⏸ adiado para a campanha final (ADR 0009); ferramenta pronta | `s2-mensagens/` | [S2](relatorios/S2-mensagens.md) |
| S3 — chamadas e cancelamento de eco | ✅ viável sem conta (AEC do Windows escolhido) · ⏸ chamada real adiada | `s3-aec/` + `voip-cli` da biblioteca | [S3](relatorios/S3-chamadas.md) |
| S4 — SQLCipher + DPAPI no store da biblioteca | ✅ viável | `s4-sqlcipher/` | [S4](relatorios/S4-sqlcipher.md) |
| S5 — orçamento de RAM do Tauri e bandeja | ✅ viável | `s5-tauri-ram/` | [S5](relatorios/S5-orcamento-ram.md) |
| S6 — notificações acionáveis sem janela | ✅ viável | `s6-toast/` | [S6](relatorios/S6-notificacoes.md) |
| L1 — licença da cadeia criptográfica | ⚠️ mitigada no código atual; jurídico pendente | — | [L1](relatorios/L1-licenca-cadeia-criptografica.md) |

## Ambiente de build nesta máquina

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin;C:\Users\<nome com acento>\Desktop\ponte\tools\strawberry-perl\perl\bin;$env:PATH"
$env:CARGO_TARGET_DIR = 'C:\Users\<NOME~1>\Desktop\ponte\target'
```

- Rust 1.100.0 (MSVC), fixado em `rust-toolchain.toml`, que é o mesmo da biblioteca.
- CMake: o do Visual Studio Build Tools 18 (a libopus precisa dele).
- Perl: Strawberry Perl 5.42.3.1 portátil em `tools/` (o OpenSSL do SQLCipher precisa dele).
- **Caminho de saída só ASCII.** O nome de usuário com acentos quebra o build script do `openssl-sys` (`FromUtf8Error`).
  O nome curto 8.3 (`<NOME~1>`) evita isso sem criar pastas fora do projeto.

## Dependência fixada

`vendor/whatsapp-rust` @ `113f86afb51e4fea60750cef9bdb2dc24890b27d` (main, 23/11/2026).
Nunca usar v0.7.0 nem anteriores: elas contêm código AGPL-3.0 (ver L1).
