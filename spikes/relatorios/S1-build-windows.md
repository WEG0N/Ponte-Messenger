# S1 — whatsapp-rust (com a pilha de chamadas `voip`) no Windows / MSVC

**Resultado: ✅ VIÁVEL, com 3 diferenças reais do Windows a acompanhar** · 23/11/2026

## Pergunta

A biblioteca, que declara o Windows como "não qualificado", compila e passa nos próprios testes no Windows com MSVC,
incluindo a pilha de chamadas?

## Ambiente

- Windows 10 IoT Enterprise LTSC 2021 (19044), i7-9750H, 15,8 GB
- Rust 1.100.0 `x86_64-pc-windows-msvc` (o mesmo `rust-toolchain.toml` da lib), MSVC 14.51 (VS Build Tools 18), Windows SDK 10.0.26100
- whatsapp-rust @ `113f86afb51e4fea60750cef9bdb2dc24890b27d` (main, 23/11/2026; ver L1 sobre por que não usar v0.7.0)

## 1. Compilação

| Alvo | Resultado |
|---|---|
| `whatsapp-rust-voip-cli` release (features `voip-mlow`, `voip-opus`, `voip-relay-native`; libopus via CMake) | ✅ compilou em **13 min 20 s**, **0 avisos**; binário de 15 MB |
| Execução do binário | ✅ inicia e mostra o uso (`voip <loopback \| listen [accept] \| call <jid>> [--video]`) |

Única exigência de ambiente: **CMake no PATH**, para o `opusic-sys` (libopus). Usei o CMake que vem com o VS Build Tools.

## 2. Testes da própria biblioteca no Windows

`cargo test --release --no-fail-fast --lib --tests` nos crates `wacore`, `wacore-binary`, `wacore-libsignal`, `wacore-noise`,
`wacore-appstate`, `whatsapp-rust-sqlite-storage` e `whatsapp-rust` (com `voip`). Duração: 47 min (compilação + execução).
Log completo: `spikes/s1/logs/tests.log`.

| Crate | Aprovados | Falhas | Ignorados |
|---|---|---|---|
| wacore | 3 003 | 4 | 2 |
| wacore-appstate | 139 | 0 | 0 |
| wacore-binary | 173 | 0 | 0 |
| wacore-libsignal (protocolo Signal) | 195 | 0 | 0 |
| wacore-noise (handshake) | 55 | 0 | 0 |
| whatsapp-rust (cliente, com `voip`) | 3 723 | 4 | 4 |
| whatsapp-rust-sqlite-storage | 161 | 0 | 0 |
| Testes de integração (87 binários) | 385 | 2 | 4 |
| **Total** | **7 834** | **10** | **10** |

**99,87 % de aprovação.** Criptografia (Signal, Noise), protocolo binário, app-state e armazenamento: 100 %.

### Análise das 10 falhas

As falhas determinísticas foram repetidas para confirmar: `signal_flush` falhou 5/5, e o MLow repetiu 3/3 os mesmos valores.

| # | Teste | Causa | Classificação |
|---|---|---|---|
| 1 | `framer_rejects_wrong_sized_chunks_loudly_in_debug_builds` | Espera um `panic` que só existe em build debug; rodamos em `--release` | Artefato do teste |
| 2 | `captured_web_session_scenarios_match_core_repair_outcomes` | Hash do fixture JSON muda porque o Git converteu LF→CRLF no checkout (`core.autocrlf=true`). **Conferido:** o arquivo em disco tem exatamente o hash acusado; o do repositório tem o esperado | Ambiente (CRLF) |
| 3 | `captured_web_key_inclusion_gate_matches_manual_core_helper` | Mesmo fixture, mesma causa | Ambiente (CRLF) |
| 4 | `direct_sdk_clock_reads_stay_at_legacy_and_native_adapter_boundaries` | O teste varre o código-fonte e compara caminhos com `/`; no Windows eles saem com `\` | Artefato do teste |
| 5 | `client_size_pins_runtime_cache_config_saving` | "Pino" do tamanho da struct `Client`: 4 312 B no Windows contra 4 320 B no Linux | Artefato do teste (layout de plataforma) |
| 6 | `an_append_mode_file_still_ends_up_holding_only_the_media` | Ao baixar mídia num arquivo aberto em modo *append*, a limpeza falha com `PermissionDenied`: no Windows, um handle só-append não pode ser truncado | **Real (Windows).** Contornável: o Ponte abre os arquivos de destino em modo escrita, nunca append |
| 7 | `signal_flush::concurrent_requests_never_spawn_a_second_worker` | "a worker stays armed": a coordenação de *retry* com espera (50→100→200 ms) se comporta diferente no Windows. Determinístico | **Real (Windows), a investigar.** Hipótese: resolução do timer do Windows (~15,6 ms). Afeta a gravação em lote do estado Signal após falhas |
| 8–10 | `mlow::golden_roundtrip_no_regression`, `encoder_output_is_last_bit_chaotic`, `lsf_seed_build_golden_checksums` | O codec de áudio **MLow** produz números ligeiramente diferentes no Windows: pico 0,4726 contra 0,5132 de referência, 1 bit diferente numa tabela de sementes. Os testes usam sinal sintético, sem arquivo de referência, então **não é CRLF** | **Real (Windows): o mais importante.** Provável causa: as funções matemáticas de ponto flutuante (`sin`, `exp`, `log`, `pow`) vêm da libm da plataforma (CRT da Microsoft contra glibc). O MLow é o codec padrão das chamadas |

## 3. O que não foi possível testar

- **Suíte E2E** (`tests/e2e`): depende de um servidor simulado do WhatsApp distribuído como imagem Docker **privada**
  (`ghcr.io/whiskeysockets-devtools/bartender`), acessível só com credencial do projeto. Sem acesso, a validação ponta a ponta fica para o S2 com conta real.
- **Exemplos:** `per_connection_memory` (do `sqlite-storage`) **não compila no Windows**, porque usa `std::os::unix::fs::DirBuilderExt`.
  É código de exemplo, não da biblioteca.

## 4. Implicações

1. **Fazer o checkout do vendor com `core.autocrlf=false`** (ou adicionar `* -text` para os fixtures no `.gitattributes`).
   Isso elimina 2 falhas e evita surpresas em fixtures e hashes.
2. **MLow no Windows é o principal risco para chamadas vindo do S1.** O codec é com perdas, então pequenas diferenças numéricas podem
   não afetar a interoperabilidade, mas isso só a chamada real (S3c) responde.
   Mitigação possível, a propor upstream: usar a crate `libm` (matemática em Rust puro, idêntica em qualquer plataforma) dentro do MLow.
   Alternativa: preferir **Opus** nas chamadas 1:1 quando o outro lado aceitar (a lib suporta `voip-libopus`).
3. **`signal_flush` no Windows:** investigar com o mantenedor antes da Fase 4; o comportamento de retry afeta a durabilidade do estado Signal.
4. **Contribuição upstream (autorizada em 23/11/2026):** os 3 achados reais (MLow, `signal_flush`, append), os artefatos de teste
   e o exemplo que só compila em Unix foram reportados numa issue consolidada:
   [oxidezap/whatsapp-rust#2111](https://github.com/oxidezap/whatsapp-rust/issues/2111).
   A questão de licença (L1) **não** foi incluída e depende de autorização à parte.
5. **CI do Ponte:** roda esta mesma suíte num runner Windows a cada atualização do vendor, com a lista de falhas conhecidas fixada.
   Uma falha nova bloqueia a atualização.

## Conclusão

**Viável.** A biblioteca compila e funciona no Windows: 7 834 testes aprovados, e criptografia, protocolo e armazenamento passam 100 %.
Das 10 falhas, 5 vêm do ambiente ou do próprio teste. As outras 5 correspondem a 3 diferenças reais do Windows,
todas contornáveis ou investigáveis.
A diferença numérica do MLow precisa ser validada numa chamada real (S3c) antes do portão final de chamadas.
