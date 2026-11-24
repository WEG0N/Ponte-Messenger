# Fase 3 — Autenticação, QR Code e sessão: relatório

**Data:** 24/11/2026 · **Situação:** implementada e testada sem conta real. A validação com conta real fica para a Fase 15
(ADR 0009).

## 1. Itens da matriz cobertos

| ID | Funcionalidade | Implementação | Validação nesta fase | Status |
|---|---|---|---|---|
| A01 | Vincular por QR | QR do servidor, desenhado em SVG no núcleo, que se renova sozinho com contagem regressiva; "Gerar novo QR" quando esgota | Mapeamento testado com eventos reais da biblioteca; com o motor real, entrou em vinculação e o servidor mandou o QR (§3) | 🟨 falta ler o QR com um celular (Fase 15) |
| A02 | Vincular por número | "Vincular com número de telefone": validação do número (10–15 dígitos) no núcleo e na interface; código exibido como `ABCD-1234`; falha com tempo de espera exibido | Contrato `pair_code_contract` (motor simulado); validação de número testada | 🟨 falta pedir o código ao servidor com número real |
| A03 | Sessão persistente | `protocol.db` da biblioteca cifrado (SQLCipher + DPAPI); o motor reabre o dispositivo existente | Testes de reabertura do banco (Fase 2) | 🟨 falta reiniciar com conta vinculada |
| A04 | Reconexão | A reconexão automática é da biblioteca; o motor traduz `Disconnected`/`ConnectFailure`/`Connected` | Mapeamento testado; roteiro `flaky_network` | 🟨 falta derrubar a rede com conta real |
| A05 | Desvinculação remota | `LoggedOut`: para o motor, fecha os bancos, **apaga chave e bancos** (com novas tentativas, porque o Windows não apaga arquivo aberto) e começa uma vinculação nova; botão "Desconectar este computador" com confirmação | Teste `wipe_removes_key_and_databases_but_keeps_logs` (3/3); contrato `logout_contract`; roteiro `logged_out_by_phone` | 🟨 falta remover pelo celular |
| A06 | Sessão substituída | `StreamReplaced` → tela "Sessão aberta em outro lugar" com **Usar aqui** (reinicia o motor) | Mapeamento testado | 🟨 |
| A07 | Cliente desatualizado / restrição | `ClientOutdated` → tela sem tentativas de reconexão; `TemporaryBan` → tela com o tempo restante | Mapeamento testado | 🟨 |

No celular, este computador aparece como **"Ponte"** em "Dispositivos conectados" (`DevicePropsOverride::with_os`).
É identidade própria, sem se passar pelo app oficial (ADR 0007).

## 2. Arquitetura implementada

- `ponte-wa-adapter`:
  - **`real::WhatsAppRustEngine`** (motor de produção);
  - **`map`** (tradução pura dos eventos da biblioteca, testada com os builders dela);
  - `normalize_phone`;
  - contratos `pair_code_contract` e `logout_contract`.
- `ponte-core-domain`: estados `Replaced`, `ClientOutdated`, `TemporarilyBanned`; eventos `PairingQrExhausted`, `PairingCodeFailed`.
- App:
  - `session.rs` (abrir e apagar sessão, testável sem Tauri);
  - comandos `current_pairing_qr`, `request_pair_code`, `restart_engine`, `logout`;
  - eventos `PairingQrEvent`, `PairingQrExhaustedEvent`, `PairingCodeFailedEvent`, `SessionWipedEvent`.
- Interface:
  - `features/pairing/Pairing.tsx` (QR e número);
  - telas de sessão substituída, versão recusada, restrição e desvinculada;
  - "Desconectar este computador" com confirmação.
- O motor padrão agora é o **real**. O simulado continua disponível com `PONTE_ENGINE=sim`, e a interface avisa quando ele está ativo.

## 3. Execução com o motor real (sem conta)

O app foi aberto com o motor real e uma pasta de dados temporária. Nenhum número nem conta foi usado, e nada foi vinculado.
O que se verificou:

- O `protocol.db` foi criado **cifrado**, e o motor entrou em `Pairing`, sem erros.
- **QR recebido do servidor:** em 45 s de execução, o log registrou `QR de vinculação recebido valid_for_secs=59`.
  O conteúdo do QR não vai para o log.
- Isso valida o caminho real até a entrega do QR: conexão Noise/WebSocket com o servidor, motor, mapeamento, SVG e evento para a interface.

## 4. Problemas encontrados e corrigidos

1. **Arquivo ainda aberto na limpeza (Windows).** Logo depois de descartar o banco, apagar `app.db` falhava com "O arquivo já está sendo
   usado por outro processo" (erro 32), porque o pool r2d2 fecha as conexões em segundo plano. Sem correção, uma desvinculação deixaria
   chave e bancos no disco. Agora a limpeza tenta de novo, com espera crescente, até 5 s, e falha explicitamente se não conseguir.
2. **Futuro recursivo sem `Send`.** O reinício do motor depois da desvinculação chama o início do motor de novo.
   Foi resolvido com `start_engine` devolvendo um futuro em `Box` com `Send` explícito.
3. Clippy: `if let` aninhados trocados por *let chains* (Rust 2024).

## 5. Testes e medições

- **Rust: 28 testes aprovados** (domínio 3, telemetria 3, segurança 5, store 4, adaptador 5, motor simulado 5, app 3).
- **Frontend: testes Vitest aprovados** (rótulos de todos os estados, durações, validação do número).
- **Clippy sem avisos; formatação ok.**
- **Fumaça (motor simulado, release):** 1ª pintura **924–1 119 ms**, memória privada **78–79 MB** (7 processos), banco cifrado.
  Com o WebView2 aquecido, a meta de 1ª pintura ≤ 1,5 s foi atingida nesta rodada.

## 6. Pendências para a Fase 15 (campanha com conta real)

Ler o QR com o celular; vincular por código; reiniciar e confirmar que a sessão sobreviveu; derrubar a rede e medir a reconexão;
remover o dispositivo pelo celular e medir o tempo até a limpeza (meta < 5 s); abrir a mesma conta em outro lugar (A06).
