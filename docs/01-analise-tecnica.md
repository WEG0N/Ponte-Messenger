# Cliente desktop de WhatsApp em Rust — Análise técnica (Fase 1)

> Versão 0.1 · 23/11/2026 · Somente análise — nenhum código de aplicação foi escrito.
> Nome de trabalho do projeto: **"Ponte"** (provisório; o nome final não pode conter "WhatsApp" — ver §9.3).
> Matriz de paridade completa: [02-matriz-paridade.md](02-matriz-paridade.md).

---

## 0. Sumário executivo

1. **Motor de conexão: whatsapp-rust (oxidezap).** Ele é superior ao Baileys em praticamente todos os critérios
   relevantes para este projeto, inclusive o mais difícil: **chamadas de voz e vídeo**. O whatsapp-rust tem pilha VoIP
   (1:1, grupo até 32, links de chamada, sala de espera, compartilhamento de tela em grupo) atrás da feature `voip`.
   O Baileys oficial só consegue *rejeitar* chamadas. Além disso, o próprio Baileys v7 já depende de um núcleo em
   Rust/WASM do mesmo autor (`whatsapp-rust-bridge`). Usar Baileys como sidecar Node acrescentaria RAM e não ganharia funcionalidade.
2. **A referência mudou.** Desde jul/2025 o WhatsApp para Windows é um wrapper WebView2 do WhatsApp Web, e há relatos
   de consumo acima de 1 GB de RAM. Isso tem duas consequências: o escopo funcional de referência ≈ WhatsApp Web + integração com o Windows;
   e existe uma margem real para sermos muito mais leves.
3. **O Tauri também usa WebView2.** A economia de RAM não vem de "não ter WebView", e sim de: núcleo em Rust,
   UI enxuta e sem lógica de protocolo, listas virtualizadas, mídia servida pelo Rust e, principalmente,
   **destruir o WebView quando o app vai para a bandeja** (o núcleo Rust continua conectado, notificando e recebendo chamadas).
4. **As maiores dificuldades** são: chamadas (áudio nativo com cancelamento de eco, vídeo H.264, Windows ainda
   "não qualificado" pela biblioteca), a materialização consistente de conversas e mensagens (a biblioteca não guarda
   mensagens, por design) e a sincronização de estado entre dispositivos sem corromper o app-state.
5. **Riscos estruturais:** o protocolo não é oficial (pode quebrar a qualquer momento), há risco de suspensão da conta
   e a biblioteca está em pré-1.0, com API instável. A mitigação central é uma **camada anti-corrupção** (`wa-adapter`)
   que isola o resto do código da biblioteca. Também prevejo spikes de viabilidade *antes* de construir as fases longas.
6. **Proposta de ordem:** a Fase 1 termina com **6 spikes de viabilidade** (incluindo uma chamada de voz real no Windows).
   Eles funcionam como portão de decisão. Se todos passarem, a arquitetura está validada. Se algum falhar, revisamos antes de investir.

**Decisões que preciso que você aprove** estão no §13.

---

## 1. Auditoria das bibliotecas

Dados coletados em 23/11/2026 dos repositórios e documentações públicas (fontes no fim do documento).

### 1.1 whatsapp-rust — `github.com/oxidezap/whatsapp-rust` (candidata principal)

| Item | Situação |
|---|---|
| Licença | MIT |
| Versão | v0.7.0 (ago/2026). Notas de release: "488 pull requests since 0.6.0, over roughly three months". Pré-1.0, com mudanças de API entre versões |
| Atividade | ~2 228 commits, 17 contribuidores, 1 issue e 2 PRs abertos, ~1,1 mil estrelas. Mantenedor principal: jlucaso |
| Linguagem | Rust edition 2024, MSRV 1.95 |
| Runtime | Tokio por padrão; núcleo `wacore` independente de runtime (roda até em ESP32) |
| Persistência | SQLite via **Diesel 2.4** (`sqlite-storage`), backends customizáveis. Guarda só estado de protocolo (Signal, app-state, dispositivo, segredos de mensagem). **Não guarda conversas nem mensagens.** O `whatsapp-chat-store` foi extraído para outro repositório e ainda não foi publicado |
| Durabilidade | `InboundDurabilityHook`: o app grava os dados antes do ACK ao servidor, com replay de pendentes. É a base para "nenhuma mensagem perdida" |
| Workspace | `wacore` (binary, noise, libsignal, appstate, derive), `waproto`, `sqlite-storage`, `tokio-transport`, `ureq-client`, plugins `metrics`/`wam`, `examples/voip-cli`, `tests/e2e`, `tests/bench-integration` |
| Vinculação | QR, código por número, passkey (opcional, exige autenticador fornecido pelo app) |
| Mensagens | Texto, mídia (upload/download/reupload), álbuns, pacotes de figurinhas, reações, edições, revogação, respostas, enquetes/quiz, recibos (lido/entregue/reproduzido), presença e digitando |
| Grupos/comunidades/canais/status | Documentados (criar grupo, comunidades com subgrupos, newsletters, status com reações) |
| App-state | Fixar, arquivar, silenciar, apagar, favoritar, marcar como lida, etiquetas, respostas rápidas, trancar conversa, favoritos |
| Privacidade | Configurações de privacidade e lista de bloqueio |
| Identidade | Suporte a LID e número de telefone (PN), com mapeamento |
| **Chamadas** | Feature `voip`: sinalização (oferta, aceite, término, multi-dispositivo), alocação de relay, **E2E-SRTP** (AES-128-CTR, chaves da sessão Signal), áudio **MLow** em Rust puro (16 kHz, quadros de 60 ms) e Opus opcional, vídeo com **H.264 Annex-B fornecido pelo app** (a lib faz RTP, reagrupamento, SRTP e pedidos de keyframe), grupo até 32, links de chamada, sala de espera até 128, compartilhamento de tela **só em grupo**, reações e levantar a mão. Segundo a documentação, foi "testado ao vivo de ponta a ponta contra o app real em 3G/WiFi/5G" |
| Limitações declaradas | "Windows/macOS are unqualified". A lib **não captura nem toca áudio e vídeo** (o app implementa `AudioSource`/`AudioSink` em PCM i16 mono 16 kHz). Não há API para encerrar chamada para todos nem para remover participante. Grupo usa sempre MLow. Disponibilidade de recursos não garante interoperabilidade em todas as combinações |
| Não encontrado | Nomes de usuário (@username), em lançamento no WhatsApp em 2026 |
| Aviso | O próprio README afirma que é um cliente não oficial e que o uso "could result in account suspension" |

### 1.2 Baileys — `github.com/WhiskeySockets/Baileys`

| Item | Situação |
|---|---|
| Licença | MIT. A dependência libsignal é **GPLv3**, e os mantenedores dizem que planejam substituí-la "to prevent licensing issues" |
| Versão | v6.7.24 (estável) e v7.0.0-rc14 (29/07/2026). A v7 está em RC desde nov/2025 e não há v7 estável |
| Atividade | ~2 267 commits, 11,7 mil estrelas, 294 issues e 55 PRs abertos. Commits esparsos desde jun/2026 |
| Runtime | Node.js (a v7 é ESM, e o Node 20 está saindo do suporte) |
| Cobertura | Madura em mensagens, mídia, grupos, privacidade, history sync e app-state (`chatModify`). Status: publicação via broadcast. Canais: só endpoints de entrar/sair citados em notas de release. Comunidades: não documentadas no README |
| **Chamadas** | **Somente `rejectCall`**. Chamadas aparecem como item futuro nas notas da v7. Os PRs de pilha completa foram fechados sem merge. Existem SDKs de terceiros (`baileys-caller`, baseado no WASM do WhatsApp Web, e `baileys-voip`), não oficiais e sem histórico de estabilidade |
| Observação | O Baileys v7 já depende de `whatsapp-rust-bridge`, um núcleo Rust/WASM do mesmo autor do whatsapp-rust |

### 1.3 Outras opções avaliadas

| Opção | Avaliação |
|---|---|
| **whatsmeow** (Go, MPL-2.0) | O mais maduro historicamente; é a base do ecossistema mautrix. Exigiria sidecar Go. Chamadas só via `meowcaller` (terceiro, MIT, recente). Serve de **referência de comportamento** para depurar divergências do protocolo, não como motor |
| **meowcaller** (Go) | Pilha VoIP para whatsmeow. É útil como segunda implementação de referência para investigar problemas de interoperabilidade de chamadas |
| whatsapp-web.js / soluções com Puppeteer | **Descartadas**: dependem de Chromium externo controlando o WhatsApp Web (proibido pelos requisitos) |
| WhatsApp Business Cloud API (oficial) | **Fora do escopo**: é uma API para empresas, não um cliente de conta pessoal |

---

## 2. Matriz de paridade funcional

Está no documento separado [02-matriz-paridade.md](02-matriz-paridade.md): 165 funcionalidades em 14 grupos (29 delas marcadas para verificação manual no app oficial)
(conexão, conversas, mensagens, mídia, contatos, grupos, comunidades, canais, status, chamadas, privacidade,
configurações, integração com Windows e outros). Cada linha tem comportamento esperado, disponibilidade no oficial,
suporte na biblioteca, implementação adicional, dependências, critério de aceitação e status.

Pontos que a auditoria já mostrou, contrariando suposições comuns:

- **Visualização única não abre no desktop oficial.** Paridade significa mostrar o aviso, não exibir a mídia.
- **Duas etapas, mudar número e apagar conta são só do celular.** No desktop, a tela deve orientar o usuário, sem botão falso.
- **"Dispositivos conectados" é informativo** num dispositivo vinculado. O gerenciamento é feito no celular.
- **Enviar localização, publicar status, listas de transmissão e transcrição de voz** precisam de confirmação na versão atual do app Windows.
  A biblioteca suporta a maioria, mas paridade exige verificar o oficial primeiro.
- **Compartilhamento de tela em chamada 1:1** é suportado no oficial, mas a biblioteca só documenta em grupo. Essa é uma lacuna a investigar ou contribuir upstream.

---

## 3. Comparativo: Rust nativo × Baileys

| Critério | whatsapp-rust | Baileys (sidecar Node + IPC) |
|---|---|---|
| Compatibilidade com WhatsApp | Alta, com LID/PN, novos tipos de mensagem e app-state recente | Alta em mensagens. A v7 estável ainda não saiu |
| Manutenção | Muito ativa (~160 PRs/mês até ago/2026), poucas issues abertas | Lenta desde meados de 2026, muitas issues abertas |
| Licença | MIT (verificar a origem de `wacore/libsignal`, §9) | MIT + libsignal GPLv3 |
| Maturidade | Pré-1.0, API instável | v6 madura; v7 em RC há 1 ano |
| Recursos | Mais amplos (comunidades, canais, status, labels, lock chat, call log) | Amplos em mensagens; lacunas em comunidades e canais |
| **Chamadas de voz e vídeo** | **Sim** (feature `voip`) | **Não** (só rejeitar) |
| Sincronização | History sync, offline sync, app-state completo e hook de durabilidade | History sync e app-state (com aviso de risco de deslogar dispositivos) |
| Mídia | Completa | Completa |
| Sessão | SQLite (Diesel), backends customizáveis | Exemplo com arquivos; o app implementa o store |
| Estabilidade | Boa em Linux; **Windows não qualificado** | Multiplataforma via Node |
| Consumo de recursos | Mesmo processo do app, sem runtime extra | Node embutido: +40–70 MB no instalador e, estimado, +60–120 MB de RAM, além de IPC serializado |
| Complexidade de integração | Chamada direta de API Rust | Processo extra, supervisão, protocolo IPC, empacotamento do Node |

**Recomendação: whatsapp-rust, sem sidecar.** O Baileys não oferece nenhum recurso que falte ao whatsapp-rust e não tem chamadas.
Para reduzir a dependência de um único projeto, a arquitetura define uma **interface de motor** (`trait WaEngine` no `wa-adapter`).
Assim, em caso de abandono, um motor alternativo pode ser plugado sem reescrever serviços, banco ou UI.
Não vamos construir esse motor alternativo agora.

---

## 4. Funcionalidades de maior dificuldade técnica

Ordenadas por risco × esforço.

| # | Funcionalidade | Por que é difícil | Abordagem |
|---|---|---|---|
| 1 | **Chamadas (voz, vídeo, grupo, tela)** | A lib entrega transporte e criptografia; **captura, reprodução, cancelamento de eco, codec de vídeo, captura de tela e renderização ficam conosco**. O Windows não é qualificado pela lib. O áudio precisa funcionar com o WebView destruído (app na bandeja). Interoperabilidade depende de servidores de relay da Meta | Áudio nativo em Rust: cpal/WASAPI + WebRTC APM (AEC3, supressão de ruído, AGC), em thread com prioridade MMCSS. Vídeo: Media Foundation (H.264 com aceleração de hardware), com OpenH264 como alternativa. Tela: Windows.Graphics.Capture. Vídeo remoto: H.264 enviado ao WebView por canal binário e decodificado com WebCodecs (hardware) em `<canvas>`. Plano B: janela nativa com wgpu. **Spike S3 na Fase 1** |
| 2 | **Materialização de conversas e mensagens** | A lib só emite eventos. Ordem, duplicatas, edições, reações e revogações que chegam *antes* da mensagem original, history sync em blocos, migração LID↔PN, mensagens indecifráveis que se resolvem depois | Crate `sync` com máquina de estados idempotente, tabela de "mutações pendentes", chave natural (chat, remetente, id), gravação transacional antes do ACK (`InboundDurabilityHook`) e testes de propriedade (proptest) com sequências embaralhadas |
| 3 | **App-state (fixar, arquivar, silenciar, etiquetas…)** | Um patch errado pode **deslogar todos os dispositivos** (aviso documentado pelo Baileys) | Só usar as ações de alto nível da lib, nunca montar patches à mão. Testes contra a conta de homologação; tratar `AppStateSyncFailed` e `DirtyState` |
| 4 | **Mídia** | Vídeo precisa sair em MP4 H.264/AAC com miniatura; figurinhas WebP 512×512 e Lottie; voz em OGG/Opus com forma de onda; streaming com busca (seek); arquivos de até 2 GB sem estourar a RAM | Pipeline em streaming no Rust; Media Foundation para transcodificação; protocolo `media://` com suporte a Range; cache com limite de memória |
| 5 | **Notificações acionáveis e chamada com app na bandeja** | Resposta inline e botões de atender/recusar exigem AUMID registrado (atalho no menu Iniciar ou MSIX) e ativação COM | Toasts via WinRT (`windows-rs`) e registro do AUMID pelo instalador. **Spike S6** |
| 6 | **Criptografia local com Diesel** | O SQLCipher exige `PRAGMA key` em cada conexão do pool da lib | `libsqlite3-sys` com `bundled-sqlcipher` (unificação de features) + customizador de conexão; se a lib não expuser isso, backend próprio que implementa os traits de store. **Spike S4** |
| 7 | **Desempenho do WebView2** | Cada janela WebView2 custa dezenas de MB | Lista virtualizada, sem bibliotecas pesadas, mídia fora do heap JS, WebView destruído na bandeja e janela de chamada separada. **Spike S5** |
| 8 | **Recursos em lançamento** (usernames, transferência de chamada, eventos) | Dependem de a biblioteca acompanhar | Acompanhar upstream, contribuir e manter status 🟥 documentado enquanto isso |
| 9 | **Transcrição de voz** | Modelo local pesado | whisper.cpp (via `whisper-rs`) com modelo baixado sob demanda, carregado só durante o uso |
| 10 | **Busca de GIFs** | Exige provedor externo (chave de API e termos de uso próprios) | Opcional e desativável; documentar a dependência |

---

## 5. Arquitetura recomendada

### 5.1 Visão geral

```
┌──────────────────────── Processo principal (Rust, Tokio) ─────────────────────────┐
│                                                                                    │
│  ┌────────────┐   comandos tipados   ┌──────────────────────────────────────────┐  │
│  │  ipc       │◀────────────────────▶│ services (casos de uso)                   │  │
│  │ (Tauri +   │   eventos agrupados  │ Messaging · Chats · Groups · Calls ·      │  │
│  │  specta)   │◀──── (16–50 ms) ─────│ Media · Contacts · Settings · Privacy     │  │
│  └─────┬──────┘                      └───┬───────────┬──────────┬───────────────┘  │
│        │ media://                        │           │          │                  │
│  ┌─────▼──────┐   ┌─────────────┐   ┌────▼─────┐ ┌───▼────┐ ┌───▼──────┐           │
│  │ media      │   │ notify      │   │ sync     │ │ voip   │ │ security │           │
│  │ cache, MF, │   │ toasts,     │   │ eventos →│ │ áudio  │ │ DPAPI,   │           │
│  │ thumbnails │   │ badge, tray │   │ estado   │ │ vídeo  │ │ SQLCipher│           │
│  └─────┬──────┘   └─────────────┘   └────┬─────┘ │ tela   │ │ Hello    │           │
│        │                                  │       └───┬────┘ └──────────┘           │
│  ┌─────▼──────────────────────────────────▼───────────▼─────┐   ┌───────────────┐  │
│  │ wa-adapter (camada anti-corrupção: trait WaEngine)       │   │ store (app.db)│  │
│  └─────────────────────────┬────────────────────────────────┘   │ Diesel+FTS5   │  │
│                            │                                     └───────────────┘  │
│  ┌─────────────────────────▼────────────────────────────────┐                       │
│  │ whatsapp-rust (Client, voip)  ──▶  protocol.db (SQLCipher)│                      │
│  └─────────────────────────┬────────────────────────────────┘                       │
└────────────────────────────┼──────────────────────────────────────────────────────┘
                             │ Noise/WebSocket · relays VoIP (UDP)
                             ▼
                     Servidores do WhatsApp

┌────────── WebView2 (React) ──────────┐   ┌──── Janela de chamada (WebView2) ────┐
│ UI pura: sem rede, sem protocolo,    │   │ criada sob demanda; vídeo remoto via │
│ sem chaves. Destruída na bandeja.    │   │ WebCodecs; controles                 │
└──────────────────────────────────────┘   └──────────────────────────────────────┘
```

### 5.2 Princípios

1. **A UI é uma projeção.** Toda a verdade fica no Rust (`app.db`). O React só pede páginas de dados (comandos) e
   recebe deltas (eventos). Fechar e recriar o WebView não perde nada.
2. **O WebView não tem rede.** A CSP bloqueia origens externas, e prévias de link, fotos, mídias e GIFs passam pelo Rust (`media://`).
   Isso reduz a superfície de ataque e impede que conteúdo remoto rastreie o usuário.
3. **Camada anti-corrupção.** Só o `wa-adapter` importa `whatsapp-rust`. O resto do código fala em tipos de domínio (`core-domain`).
   Uma quebra de API da lib fica contida em um crate.
4. **Durabilidade antes do ACK.** Toda mensagem recebida é gravada no `app.db` dentro do hook de durabilidade, antes de confirmar ao servidor.
5. **Outbox persistente.** Toda mensagem enviada nasce numa tabela `outbox` com id gerado localmente e é reenviada após falha ou reinício.
   O id idempotente impede duplicatas.
6. **Eventos agrupados.** O fluxo do protocolo pode gerar milhares de eventos/s durante a sincronização. O `ipc` agrupa os deltas
   em janelas de 16–50 ms para não saturar a UI.
7. **Sem dados fictícios.** Nenhuma tela é montada antes que o serviço correspondente funcione contra a conta real.

### 5.3 Persistência

| Banco | Conteúdo | Dono |
|---|---|---|
| `protocol.db` | Chaves Signal, app-state, dispositivo, segredos de mensagem | whatsapp-rust (SqliteStore) |
| `app.db` | Conversas, mensagens, reações, recibos, contatos, grupos, canais, status, chamadas, configurações, outbox, mutações pendentes, índices FTS5 | crate `store` |
| `media/` | Arquivos de mídia por hash, cifrados (XChaCha20-Poly1305) | crate `media` |

Os dois bancos são cifrados com SQLCipher. A chave mestra aleatória é protegida por **DPAPI** (vinculada ao usuário do Windows)
e, opcionalmente, também pelo bloqueio do app (senha com Argon2id ou Windows Hello).
O `app.db` usa Diesel para dividir o mesmo `libsqlite3-sys` com a lib e evitar conflito de linkagem.
A escrita passa por uma thread dedicada de gravação, e a leitura por um pool.

### 5.4 Chamadas (detalhe)

```
Microfone ─ cpal/WASAPI ─▶ WebRTC APM (AEC3, NS, AGC) ─▶ PCM 16 kHz ─▶ AudioSource ─┐
Alto-falante ◀─ cpal ◀── referência de eco ◀────────────── AudioSink ◀─────────────┤
Câmera ─ Media Foundation ─▶ H.264 (hw) Annex-B ─────────────────────────────────▶ │ whatsapp-rust
Tela ─ Windows.Graphics.Capture ─▶ MF H.264 ─────────────────────────────────────▶ │ voip (SRTP,
Vídeo remoto ◀─ WebCodecs (WebView) ◀── canal binário Tauri ◀── Annex-B ◀──────────┘ relay, MLow/Opus)
```

- As threads de áudio rodam com prioridade MMCSS ("Pro Audio"), e o áudio funciona mesmo sem nenhuma janela aberta.
- Os dispositivos são enumerados e trocados a quente pelo `voip`. A UI só envia a escolha.
- Plano B para o vídeo remoto, se o WebCodecs não atender em desempenho: decodificar no Rust (Media Foundation) e renderizar numa janela-filha com wgpu.

### 5.5 Por que Tauri 2 + React (e não UI nativa em Rust)

Avaliei Slint, iced, egui e GPUI. Uma UI nativa reduziria a RAM base (estimativa de 40–80 MB a menos), mas exigiria
implementar por conta própria: compositor de texto rico com formatação e menções, emoji colorido no Windows, Lottie,
player de vídeo, miniaturas de PDF, corretor ortográfico e acessibilidade completa (ainda parcial nesses toolkits).
Isso multiplicaria o prazo e colocaria a paridade em risco.

**Recomendação:** Tauri 2 + React + TypeScript + Tailwind + shadcn/ui, com disciplina de desempenho (§10).
Como o núcleo não conhece a UI, uma UI nativa pode ser adicionada no futuro sem refazer o backend.

---

## 6. Estrutura inicial de diretórios

```
ponte/
├─ Cargo.toml                  # workspace Rust (versões fixadas)
├─ package.json                # pnpm workspace
├─ rust-toolchain.toml         # Rust ≥ 1.95 (MSRV da whatsapp-rust)
├─ crates/
│  ├─ core-domain/             # tipos de domínio (ChatId, Message, Receipt…), sem IO
│  ├─ wa-adapter/              # ÚNICO crate que importa whatsapp-rust; trait WaEngine
│  ├─ store/                   # app.db: schema, migrações Diesel, FTS5, repositórios
│  ├─ sync/                    # eventos → estado; idempotência; mutações pendentes; outbox
│  ├─ media/                   # download/upload em streaming, cache, miniaturas, transcodificação, media://
│  ├─ voip/                    # áudio (cpal + APM), vídeo (MF), tela (WGC), dispositivos
│  ├─ notify/                  # toasts WinRT, AUMID, badge, sons
│  ├─ security/                # DPAPI, SQLCipher, cifragem de mídia, bloqueio do app, Windows Hello
│  ├─ services/                # casos de uso; orquestra os crates acima
│  ├─ ipc/                     # comandos e eventos Tauri tipados (tauri-specta → TypeScript)
│  └─ telemetry/               # tracing com redação de PII; métricas locais de desempenho
├─ apps/
│  └─ desktop/
│     ├─ src-tauri/            # binário: main.rs, tauri.conf.json, capabilities/, icons/
│     └─ src/
│        ├─ app/               # rotas, layout, providers
│        ├─ features/          # auth, chats, conversation, composer, media-viewer, contacts,
│        │                     # groups, communities, channels, status, calls, search, settings
│        ├─ components/ui/     # shadcn/ui (customizado com tokens próprios)
│        ├─ lib/ipc/           # bindings gerados (não editar à mão)
│        ├─ stores/            # estado de UI (Zustand), normalizado
│        ├─ styles/            # tokens de design (cores, tipografia, espaçamento)
│        └─ i18n/              # pt-BR, en
├─ tools/
│  ├─ perf-harness/            # medição de RAM/CPU da árvore de processos (incluindo WebView2)
│  └─ codegen/
├─ tests/
│  ├─ e2e/                     # WebdriverIO + tauri-driver
│  ├─ homologation/            # roteiros com conta real (semiautomatizados)
│  └─ fixtures/                # eventos gravados e anonimizados para testes de sync
├─ docs/
│  ├─ 01-analise-tecnica.md
│  ├─ 02-matriz-paridade.md
│  ├─ adr/                     # decisões de arquitetura (uma por arquivo)
│  ├─ benchmarks.md
│  ├─ riscos.md
│  └─ paridade/evidencias/     # capturas do app oficial por ID da matriz
└─ .github/workflows/          # CI: lint, testes, build Windows, instalador, perf
```

---

## 7. Dependências e bibliotecas

As versões exatas serão fixadas no lockfile na Fase 2, sempre a última estável com pelo menos duas semanas de publicação.

### 7.1 Rust

| Área | Crates | Observação |
|---|---|---|
| Motor | `whatsapp-rust` (rev git fixada) com features `voip`, `voip-libopus` | Atualização só por PR dedicado, com a suíte de homologação |
| Assíncrono | `tokio`, `tokio-util`, `futures` | — |
| App | `tauri` 2 + plugins `single-instance`, `global-shortcut`, `autostart`, `updater`, `dialog`, `clipboard-manager`, `opener`, `window-state` | Bandeja via API nativa do Tauri 2 |
| IPC tipado | `specta`, `tauri-specta` | Gera tipos TypeScript |
| Banco | `diesel` (sqlite, r2d2), `diesel_migrations`, `libsqlite3-sys` (`bundled-sqlcipher`) | FTS5 habilitado |
| Windows | `windows` (windows-rs): Media Foundation, WinRT Toast, DPAPI, Windows Hello, Graphics.Capture, Taskbar, MMCSS | API oficial da Microsoft |
| Áudio | `cpal` (WASAPI), `webrtc-audio-processing` (AEC3/NS/AGC), `audiopus` ou o Opus da lib, `ogg` | O build do APM no MSVC entra no spike S3 |
| Vídeo | Media Foundation (via `windows`); `openh264` como alternativa em software | Codecs do Windows evitam distribuir encoder próprio |
| Imagem | `image`, `fast_image_resize`, `libwebp-sys`/`webp` | Figurinhas e miniaturas |
| Áudio (análise) | `symphonia` | Forma de onda e duração |
| Rede auxiliar | `reqwest` (rustls) | Prévias de link e GIF, com limites rígidos |
| Criptografia local | `chacha20poly1305`, `argon2`, `zeroize`, `secrecy`, `rand` | Só primitivas auditadas (RustCrypto) |
| Erros e logs | `thiserror`, `anyhow` (só no binário), `tracing`, `tracing-subscriber`, `tracing-appender` | Camada de redação obrigatória |
| Alocação | `mimalloc` | Menor fragmentação |
| Transcrição (opcional) | `whisper-rs` | Só carregado sob demanda |
| Testes | `cargo-nextest`, `proptest`, `insta`, `criterion`, `tokio-test` | — |

### 7.2 Frontend

| Área | Pacotes |
|---|---|
| Base | React 19, TypeScript, Vite |
| Estilo | Tailwind CSS 4, shadcn/ui (Radix), `lucide-react` |
| Estado e rotas | Zustand, TanStack Router |
| Listas | `react-virtuoso` (lista de conversas e mensagens com rolagem invertida) |
| Compositor | Lexical (formatação, menções, emoji, colar arquivos) |
| Animações | CSS + Motion, de forma pontual |
| Emoji | `emojibase` (dados) + fonte Noto Color Emoji (OFL) ou Twemoji (CC-BY) |
| Figurinhas animadas | `@lottiefiles/dotlottie-web` |
| i18n | `i18next` + `Intl` nativo para datas e números |
| Qualidade | Biome (lint e formatação), Vitest, Testing Library, WebdriverIO + `tauri-driver` |

### 7.3 Ferramentas

Rust MSVC toolchain, Visual Studio Build Tools, pnpm, `cargo-deny` (licenças e vulnerabilidades), `cargo-audit`,
`cargo-about` (geração de licenças de terceiros), certificado de assinatura de código (Fase 14).

---

## 8. Roadmap detalhado

As fases foram **reorganizadas por dependência técnica e risco**. A principal mudança é antecipar os spikes de
viabilidade, inclusive o de chamadas, para a Fase 1. A UI de cada recurso é construída **junto com o recurso**,
nunca antes, para respeitar a regra de não ter telas demonstrativas. A Fase 12 é de refinamento, não de criação de telas.

Tamanho relativo: P (pequeno) · M · G · GG.

| Fase | Conteúdo | Depende de | Tamanho |
|---|---|---|---|
| **1 — Auditoria e viabilidade** | Este documento; verificação manual de todas as linhas 🔎 da matriz; ADRs; **spikes**: S1 build da whatsapp-rust (com `voip`) no Windows/MSVC; S2 vincular conta de homologação e trocar mensagens; S3 chamada de voz 1:1 real no Windows com cpal + APM; S4 SQLCipher com o store da lib; S5 orçamento de RAM do Tauri (vazio, lista de 5 000 itens, WebView destruído na bandeja); S6 toast com resposta inline e AUMID | — | M |
| **2 — Fundação** | Monorepo, CI no Windows, crates esqueleto, `wa-adapter` + `trait WaEngine`, IPC tipado, logs com redação, tokens de design, harness de desempenho, instalador de desenvolvimento | 1 | M |
| **3 — Autenticação e sessão** | QR, código por número, sessão persistente cifrada, reconexão, logout remoto, estados de erro (A01–A07) | 2 | M |
| **4 — Sincronização, contatos e conversas** | Materializador (`sync`), history/offline sync, lista de conversas, contatos, fotos, app-state (B01–B13, E01–E05) | 3 | GG |
| **5 — Mensagens e interações** | C01–C32: envio/recebimento, outbox, formatação, respostas, encaminhar, editar, apagar, reações, enquetes, recibos, presença, temporárias, fixadas, favoritas, busca FTS | 4 | GG |
| **6 — Mídia** | D01–D16: imagens, vídeos, documentos, voz (gravação nativa), figurinhas, visualizador, editor, armazenamento | 5 | G |
| **7 — Notificações e Windows** | M01–M09: toasts acionáveis, badge, bandeja com WebView destruído, inicialização, atalhos, instância única | 5 | M |
| **8 — Grupos, comunidades e canais** | F01–F11, G01–G06, H01–H06 | 5 | G |
| **9 — Status e recursos adicionais** | I01–I09, N01–N05, transcrição (D08) | 6 | M |
| **10 — Chamadas** | J01–J14: voz 1:1 → vídeo 1:1 → grupo → tela → links/sala de espera → histórico | 6, 7 | GG |
| **11 — Privacidade e configurações** | K01–K12, L01–L12 | 5 | M |
| **12 — Refinamento visual** | Consistência, animações, acessibilidade (leitor de tela, contraste, teclado), responsividade, revisão de estados vazios e de erro | 4–11 | M |
| **13 — Otimização, segurança e testes** | Metas de desempenho, revisão de segurança, fuzzing de parsers de mídia, testes de longa duração (7 dias), recuperação de falhas | todas | G |
| **14 — Empacotamento e atualização** | Instalador NSIS (com bootstrap do WebView2), MSI opcional, assinatura de código, updater assinado com canais estável/beta, notas de versão | 13 | M |

Fluxo contínuo em todas as fases: matriz atualizada, testes automatizados, medição de desempenho no CI e homologação na conta real.

---

## 9. Riscos

### 9.1 Riscos técnicos

| Risco | Prob. | Impacto | Mitigação |
|---|---|---|---|
| Mudança de protocolo pela Meta quebra a conexão | Alta | Alto | Lib ativa; `wa-adapter` isolado; tratar `ClientOutdated`; canal de atualização rápida; monitorar o upstream |
| whatsapp-rust muda a API (pré-1.0) | Alta | Médio | Rev fixada; atualizações em PR dedicado; impacto contido no `wa-adapter` |
| Windows "não qualificado" pela lib | Média | Alto | Spike S1/S3 na Fase 1; CI no Windows desde o 1º dia; reportar e contribuir com correções upstream |
| Interoperabilidade de chamadas (relays, codecs, grupo) | Média | Alto | Spike S3; testes com celular real em várias redes; meowcaller como referência de depuração |
| Build do WebRTC APM no MSVC | Média | Médio | Avaliar no S3; alternativas: AEC de sistema do Windows (modo de comunicação WASAPI) ou `aec3` em Rust |
| Mantenedor principal concentrado (bus factor) | Média | Alto | Fork espelhado; conhecimento interno do código da lib; `trait WaEngine` |
| Corrupção de app-state desloga dispositivos | Baixa | Alto | Só ações de alto nível; testes em conta de homologação, nunca na pessoal |
| Consumo do WebView2 acima da meta | Média | Médio | Spike S5; WebView destruído na bandeja; orçamento por tela no CI |
| WebView2 ausente (ex.: Windows 10 LTSC) | Média | Médio | Instalador com bootstrap/instalação offline do WebView2 |
| Recursos novos sem suporte na lib (usernames etc.) | Alta | Médio | Status 🟥 documentado; contribuição upstream |
| Licença de `wacore/libsignal` | A verificar | Alto | Se for derivado do libsignal da Signal (AGPL-3.0), isso afeta a distribuição. Verificar na Fase 1 com `cargo-deny` e leitura do histórico do crate |
| Codecs H.264 | Baixa | Médio | Usar Media Foundation (codec licenciado com o Windows); OpenH264 só como alternativa |

### 9.2 Riscos de usar protocolo não oficial

- **Termos de Serviço.** Os termos do WhatsApp proíbem acessar o serviço por meios não autorizados e criar clientes derivados.
  Usar este app é uma violação dos termos, independentemente da qualidade técnica.
- **Suspensão da conta.** O próprio whatsapp-rust avisa que o uso pode levar à suspensão. Há eventos específicos para isso
  (`TemporaryBan`, restrição 463). Comportamento parecido com automação (envio em massa, contatos desconhecidos) aumenta o risco.
- **Quebra sem aviso.** Uma atualização do servidor pode impedir a conexão até a lib ser corrigida. Não existe SLA.
- **Recursos podem ser bloqueados seletivamente** para clientes que não se identificam como oficiais.
- **Sem suporte da Meta** e sem garantia de privacidade equivalente à do app oficial na parte local (que é responsabilidade nossa).

**Recomendações:** desenvolvimento e homologação só com números dedicados de teste, nunca com a conta pessoal ou de trabalho.
Uso pessoal até haver orientação jurídica. Nenhuma automação de envio.

### 9.3 Identidade e marca

O app não pode se apresentar como produto da Meta. Isso implica: nome sem "WhatsApp", ícone e paleta próprios
(sem o verde e o balão característicos), aviso de não afiliação na tela de vinculação e em "Sobre", e nenhum uso dos emojis ou sons proprietários do WhatsApp.
A distribuição pela Microsoft Store provavelmente seria recusada. Distribuição por site próprio, se for pública, exige análise jurídica antes.

---

## 10. Desempenho: metas e metodologia

### 10.1 Metas iniciais (a validar no spike S5)

As metas são preliminares. O spike S5 pode ajustá-las com dados reais, e qualquer ajuste será documentado.

| Métrica | Meta | Referência |
|---|---|---|
| RAM com janela aberta, desconectado | ≤ 130 MB | — |
| RAM conectado, 2 000 conversas na lista | ≤ 180 MB | App oficial: relatos acima de 1 GB |
| RAM com 5 conversas abertas com mídia | ≤ 260 MB | — |
| RAM na bandeja (WebView destruído, conectado) | ≤ 60 MB | — |
| RAM em chamada de voz / vídeo 1:1 | +40 MB / +120 MB | — |
| CPU em repouso conectado (média de 5 min) | < 0,3 % | — |
| CPU durante a sincronização inicial | Livre, mas a UI deve manter quadros < 50 ms | — |
| Inicialização a frio até a lista interativa | ≤ 1,5 s (SSD) | — |
| Inicialização a quente | ≤ 0,7 s | — |
| Abrir → conectado | ≤ 3 s em rede boa | — |
| Abrir uma conversa (últimas 50 mensagens) | ≤ 100 ms | — |
| Instalador (sem WebView2 offline) | ≤ 15 MB | — |
| Banco local | ≤ 1,5× o volume de texto, incluindo índices FTS | — |

### 10.2 Metodologia

- **O que se mede:** a soma da *private working set* da **árvore inteira de processos** (incluindo os `msedgewebview2.exe` filhos),
  amostrada a cada 500 ms pelo `tools/perf-harness` (PDH/ETW). Medir só o processo principal esconderia o custo real.
- **Cenários roteirizados** e repetíveis, com a mesma conta de homologação e o mesmo volume de dados, numa **máquina de referência documentada** (CPU, RAM, disco).
- **Comparação lado a lado** com o app oficial, na mesma máquina e na mesma conta.
- **No CI:** benchmarks `criterion` do núcleo (decodificação, materialização, consultas) e um orçamento de RAM do frontend.
  Uma regressão acima de 10 % bloqueia o merge.
- Resultados publicados em `docs/benchmarks.md` a cada fase.

---

## 11. Estratégia de testes

| Nível | O quê | Ferramenta |
|---|---|---|
| Unidade | Domínio, parsers, formatação, cifragem | `cargo nextest`, Vitest |
| Propriedade | Materializador recebendo eventos fora de ordem, duplicados ou parciais → estado final idêntico | `proptest` |
| Contrato | Tipos IPC gerados ↔ uso no frontend | `tauri-specta` + `tsc` no CI |
| Integração | `services` + `store` + `wa-adapter` com motor simulado (fixtures gravadas e anonimizadas) | `tokio-test`, `insta` |
| E2E de UI | Fluxos completos no app empacotado | WebdriverIO + `tauri-driver` |
| **Homologação real** | Duas contas de teste: o app vinculado à conta A e um celular com a conta B. Roteiro por ID da matriz, com evidência anexada | `tests/homologation/` (semiautomatizado) |
| Longa duração | 7 dias conectado: vazamento de memória, reconexões, sem perda nem duplicação | perf-harness |
| Segurança | Varredura de PII em logs, fuzzing de parsers de mídia, revisão de capabilities do Tauri e da CSP | `cargo-fuzz`, testes dedicados |

---

## 12. Critérios de aceitação por fase

| Fase | Critério para encerrar |
|---|---|
| 1 | Nenhuma linha 🔎 restante na matriz; ADRs aprovados; **os 6 spikes com resultado documentado**; S1, S2 e S3 aprovados (sem eles, a arquitetura é revisada antes da Fase 2); licença de `wacore/libsignal` esclarecida |
| 2 | CI verde no Windows; build reproduzível; app abre uma janela vazia dentro do orçamento de RAM; logs passam no teste de PII; tipos IPC gerados automaticamente |
| 3 | Vinculação por QR e por código numa conta real; sessão sobrevive a reinício; reconexão em < 5 s após a rede voltar; desvinculação remota limpa os dados; bancos ilegíveis fora do app |
| 4 | Lista de conversas idêntica à do celular após a sincronização; fixar, arquivar, silenciar e marcar como lida sincronizam nos dois sentidos; teste de propriedade do materializador passa com 10 000 sequências aleatórias |
| 5 | Todas as linhas C validadas na conta real; 0 duplicatas e 0 perdas em teste de 10 000 mensagens com quedas de rede forçadas; busca < 100 ms em 100 000 mensagens |
| 6 | Todos os tipos de mídia enviados pelo app abrem corretamente no celular e vice-versa; arquivo de 2 GB sem ultrapassar +50 MB de RAM; voz gravada tem forma de onda no celular |
| 7 | Resposta inline pelo toast funciona; badge correto; RAM na bandeja ≤ meta; nenhuma notificação de conversa silenciada |
| 8 | Todas as linhas F, G e H validadas com permissões de admin e de membro comum |
| 9 | Linhas I e N avaliadas; as implementadas validadas; as indisponíveis documentadas com motivo |
| 10 | Voz e vídeo 1:1 nos dois sentidos com celular real por 30 min sem queda; grupo com 8 participantes; compartilhamento de tela; sem eco no alto-falante de notebook; chamada atendida com o app na bandeja |
| 11 | Toda configuração altera o comportamento real e sincroniza quando o protocolo permite; nenhuma opção decorativa |
| 12 | Auditoria de acessibilidade (navegação só por teclado, Narrador do Windows, contraste AA); revisão visual de todas as telas nos temas claro e escuro |
| 13 | Todas as metas de desempenho atingidas ou desvio justificado; teste de 7 dias sem vazamento; revisão de segurança sem achados altos em aberto |
| 14 | Instalador assinado instala numa máquina limpa (inclusive sem WebView2); atualização automática testada de N-1 para N; desinstalação remove os dados se o usuário pedir |

**Critério global do projeto:** todos os critérios da sua seção 10 (matriz avaliada, funcionalidades viáveis implementadas e
testadas na conta real, instalador funcional, nenhuma tela demonstrativa, testes aprovados, desempenho documentado).

---

## 13. Decisões para sua aprovação

1. **Motor:** whatsapp-rust, sem sidecar Baileys.
2. **UI:** Tauri 2 + React (com destruição do WebView na bandeja), em vez de UI nativa em Rust.
3. **Ordem das fases:** a reorganização do §8, com spikes de viabilidade (inclusive de chamada) na Fase 1 e Notificações antecipadas para a Fase 7.
4. **Contas de homologação:** preciso de dois números dedicados de teste (um vinculado ao app, outro num celular), nunca a sua conta pessoal.
5. **Distribuição:** uso pessoal/privado ou distribuição pública? Isso muda a necessidade de análise jurídica, de certificado de assinatura e da infraestrutura do updater.
6. **Nome e identidade visual** (o nome "Ponte" é só provisório).
7. **Escopo Business:** incluir os recursos de conta WhatsApp Business (etiquetas, respostas rápidas, catálogo) na paridade?

---

## Fontes consultadas (23/11/2026)

- whatsapp-rust: [repositório](https://github.com/oxidezap/whatsapp-rust), [releases](https://github.com/oxidezap/whatsapp-rust/releases), [documentação](https://whatsapp-rust.jlucaso.com/introduction), [guia de VoIP](https://whatsapp-rust.jlucaso.com/guides/voip-calls.md), [eventos](https://whatsapp-rust.jlucaso.com/concepts/events.md), [armazenamento](https://whatsapp-rust.jlucaso.com/concepts/storage.md), [instalação](https://whatsapp-rust.jlucaso.com/installation.md)
- Baileys: [repositório](https://github.com/WhiskeySockets/Baileys), [releases](https://github.com/WhiskeySockets/Baileys/releases), [issue de chamadas #40](https://github.com/WhiskeySockets/Baileys/issues/40)
- Chamadas de terceiros: [meowcaller](https://github.com/purpshell/meowcaller), [baileys-caller](https://github.com/krsna081/baileys-caller), [baileys-voip](https://github.com/SheIITear/baileys-voip)
- App Windows → WebView2: [Windows Latest](https://www.windowslatest.com/2025/07/21/whatsapp-for-windows-11-is-switching-back-to-), [Neowin](https://www.neowin.net/news/whatsapp-for-windows-is-ditching-uwp-for-a-web-app/), [Notebookcheck](https://www.notebookcheck.net/WhatsApp-ditches-native-Windows-11-app-in-favor-of-Microsoft-WebView2.1063682.0.html), [Daring Fireball (nov/2025)](https://daringfireball.net/2025/11/meta_whatsapp_windows_shitty_web_app)
- Chamadas no Web/desktop (jul/2026): [blog do WhatsApp](https://blog.whatsapp.com/introducing-web-calling-on-whatsapp-plus-more-new-updates), [MacRumors](https://www.macrumors.com/2026/07/29/whatsapp-web-calling-waiting-room-features/)
