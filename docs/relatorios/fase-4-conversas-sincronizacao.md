# Fase 4 — Contatos, conversas e sincronização: relatório

**Data:** 24/11/2026 · **Situação:** implementada e testada sem conta real. A validação com conta real (lista idêntica à do
celular, ações nos dois sentidos) fica para a Fase 15 (ADR 0009).

## 1. Itens da matriz cobertos

| ID | Funcionalidade | Implementação | Validação nesta fase | Status |
|---|---|---|---|---|
| A08 | Sincronização inicial e offline | Blocos de histórico decodificados fora da thread do motor e convertidos em fatos; mensagens ao vivo (inclusive as recebidas offline) gravadas **antes do ACK** ao servidor pelo gancho de durabilidade da biblioteca; barra de progresso na lista | Conversão testada com protobufs montados nos testes; materialização de 110 mil fatos medida (§4) | 🟨 falta sincronizar uma conta real |
| B01 | Lista de conversas | Lista virtualizada (react-virtuoso): título, prévia ("Você: …"), horário relativo, contador de não lidas, ícones de fixada e silenciada | Ordem e conteúdo testados no materializador; 5 000 conversas consultadas em 10–15 ms | 🟨 sem ícone de recibo nem "digitando" (C13/C14, Fase 5) |
| B02 | Fixar | Ação → `chat_actions().pin/unpin` no WhatsApp e fato local; fixadas no topo, a mais recente primeiro; **limite de 3** no núcleo, com mensagem clara | Semântica, ordem e limite testados | 🟨 |
| B03 | Arquivar | Arquivar/desarquivar; entrada "Arquivadas (n)" e tela própria | Testado | 🟨 "manter arquivadas" é configuração (Fase 11) |
| B04 | Silenciar | 8 horas, 1 semana, sempre, reativar; ícone e contador em cinza | Testado | 🟨 a supressão de notificações chega com as notificações (Fase 7) |
| B05 | Marcar como lida/não lida | Ação no menu; "não lida" manual aparece no filtro Não lidas | Testado | 🟨 marcar ao abrir depende das confirmações de leitura (Fase 5) |
| B06 | Apagar / limpar conversa | Com confirmação; **as mensagens saem do disco**, não só da tela; mensagem nova depois do "apagar" faz a conversa voltar | Testado | 🟨 a limpeza de mídia chega com a mídia (Fase 6) |
| B07 | Filtros | Tudo · Não lidas (com contagem) · Grupos · busca por nome | 2–15 ms em 5 000 conversas | 🟨 falta Favoritos (depende de B09) |
| E01 | Lista de contatos | Nomes da agenda do celular e nome de perfil (`~nome`); abrir a conversa quando existe | Testado | 🟨 |
| E02 | Pesquisa de contatos | Por nome e por número | Testado | 🟨 recado (status) chega com E04 |

Ficaram para depois: **B13** (nova conversa) entra com o envio (Fase 5); **E03** (fotos de perfil) entra com a mídia
(Fase 6). Até lá, o avatar mostra as iniciais sobre uma cor estável por conversa.

## 2. Arquitetura implementada

- **`ponte-core-domain::chat`:**
  - tipos de conversa e de mensagem; `MessageRecord`, cujo `Debug` não mostra chat, autor nem texto;
  - `SyncFact`, a linguagem comum entre o motor e o banco;
  - `ChatAction`, as ações pedidas pela interface.
- **`ponte-sync` (crate novo):** o materializador e as consultas.
  - **O mais recente vence, campo a campo.** Cada campo sincronizável guarda o próprio carimbo.
    Quando dois fatos têm o mesmo carimbo, vence o maior valor, então o resultado não depende da ordem de chegada.
  - **Apagar e limpar removem as mensagens do disco.** Uma mensagem anterior a um "apagar" já aplicado não volta a
    entrar, mesmo que chegue depois.
  - **Não lidas** = retrato do celular (do histórico), quando é mais novo que a última leitura, mais as recebidas depois
    dele.
  - **A última mensagem fica na própria conversa.** É sempre a maior (horário, id, sentido) entre as presentes e é
    recalculada ao apagar ou limpar, para que a lista não consulte a tabela de mensagens linha a linha.
  - Consultas: `list_chats` (filtro e busca), `messages` (paginação por horário), `contacts`.
- **`ponte-store`:** migração `chats` com as tabelas `chats`, `messages` (chave `(chat, id, from_me)`) e `contacts`, e
  índices para a página de mensagens e para a contagem de não lidas.
- **`ponte-wa-adapter`:**
  - `convert` traduz histórico, mensagens ao vivo e atualizações de app-state (fixar, arquivar, silenciar, lida, apagar,
    limpar, contatos, nome de perfil) em fatos;
  - o trait `SyncSink` grava os fatos;
  - `WaEngine::chat_action` envia a ação ao WhatsApp e só aplica o fato local depois que o servidor aceita.
- **Motor simulado:**
  - passo `Sync` e implementação de `chat_action`;
  - o roteiro padrão gera **40 conversas sintéticas** com números fictícios `5500900000xxx`. A interface avisa que o
    motor é simulado.
- **App:**
  - `DbSink` grava no `app.db` cifrado;
  - comandos `list_chats`, `chat_messages`, `list_contacts` e `chat_action`, com o trabalho de banco fora da thread
    principal;
  - eventos `ChatsChangedEvent` (no máximo um a cada 150 ms durante rajadas de histórico) e `HistorySyncProgressEvent`.
- **Interface:**
  - área de trabalho com as abas Conversas, Contatos e Conta;
  - lista com filtros, busca, Arquivadas e menu de ações (clique direito ou "⋯"), que pede confirmação para apagar e
    limpar;
  - conversa em modo leitura: separadores de dia, nome do autor em grupos, carregamento de mensagens antigas ao rolar
    para cima;
  - rodapé honesto: "O envio de mensagens chega na próxima versão".

## 3. Problemas encontrados e corrigidos

1. **Não lidas erradas depois do histórico.** Uma conversa que o celular informava como lida (0 não lidas) mostraria
   todas as mensagens recebidas do histórico como não lidas, porque só a leitura explícita contava. Agora o retrato do
   celular vale até o carimbo dele. Há um teste de regressão: `history_snapshot_with_zero_unread_does_not_count_old_messages`.
2. **Lista lenta com muitas conversas.** A primeira versão fazia 5 subconsultas por conversa e levava **~320 ms** para
   5 000 conversas.
   - Com a última mensagem guardada na conversa e um índice para a contagem de não lidas, o tempo caiu para
     **10–15 ms** no cenário realista.
   - No pior caso (todas as 5 000 com mensagens não lidas), fica em ~100 ms.
3. **Tipos `i64` no TypeScript.** O gerador de tipos recusa `i64` para não perder precisão.
   - Os tempos expostos à interface são `f64`, que é exato até 2^53 e cabe com folga em milissegundos.
   - O gerador declara `f64` como `number | null`, porque o JSON não tem NaN. As funções de formatação aceitam `null`.
4. Clippy: `unwrap` nas funções auxiliares dos testes de integração (liberado só nesses arquivos) e `?` no lugar de um
   `else { return None }`.

## 4. Testes e medições

- **Teste de propriedade (critério da Fase 4): 10 000 sequências aleatórias aprovadas.**
  - Cada sequência embaralha e repete fatos de 3 conversas: mensagens, fixar, arquivar, silenciar, lida/não lida,
    apagar, limpar, contatos e retratos de não lidas.
  - Os carimbos ficam num intervalo pequeno, para forçar empates.
  - Verificação: o estado visível (as 4 listas e as mensagens) é idêntico ao da ordem canônica.
  - Antes da Fase 4 foi feita uma checagem por mutação: com o desempate quebrado de propósito, o teste falha.
- **Semântica do materializador:** 13 testes legíveis, um por regra (inclusive busca de contato por número e limite de
  3 fixadas).
- **Rust (workspace): 48 testes aprovados** (domínio 5, app 3, segurança 5, store 4, sync 14, telemetria 3,
  adaptador 8, motor simulado 6), mais a medição de desempenho, que roda à parte. Clippy sem avisos; formatação ok.
- **Frontend:** tipos verificados (`tsc`) e testes Vitest de formatação (horários relativos, separadores de dia,
  iniciais, silêncio).
- **Desempenho do materializador** (release, banco cifrado, 5 000 conversas × 20 mensagens, `tests/perf.rs`):

| Medida | Resultado | Meta |
|---|---|---|
| Materializar 110 715 fatos | ~5,7 s (≈ 19 mil fatos/s) | A08: 1ª sincronização usável < 60 s com 1 000 conversas |
| Lista, filtros e busca (90 % lidas) | 10–15 ms | B07: troca de filtro < 50 ms |
| Lista, pior caso (todas não lidas) | ~100 ms | — |
| Página de mensagens | < 1 ms | — |

- **Fumaça (release, motor simulado com 40 conversas), 3 rodadas:** 1ª pintura **917–1 111 ms**; memória privada
  **84–87 MB** em 7 processos (orçamento 130 MB); banco cifrado. São ~6 MB a mais que na Fase 3, com a lista de
  conversas montada.

## 5. Limitações conhecidas

- **Histórico sem gancho de durabilidade.** Se o app fechar no meio da gravação de um bloco de histórico, o bloco não
  é pedido de novo. As mensagens ao vivo já são gravadas antes do ACK ao servidor.
- **Identidades duplicadas (LID e número).** A mesma pessoa pode aparecer como duas conversas quando o WhatsApp usa
  os dois identificadores. A fusão depende do mapeamento LID↔número da biblioteca e entra na Fase 5, junto com o envio.
- **Velocidade de materialização.** Cada consulta SQL ainda é preparada de novo a cada fato. Cachear as consultas
  preparadas está anotado para a Fase 13 (desempenho).
- **Uma resposta só com a lista inteira.** Com dezenas de milhares de conversas, convém paginar o IPC. Também fica para
  a Fase 13, com medição.

## 6. Pendências para a Fase 15 (campanha com conta real)

- Comparar a lista com a do celular depois da 1ª sincronização: ordem, títulos, prévias e não lidas.
- Fixar, arquivar, silenciar, marcar como lida/não lida, apagar e limpar, nos dois sentidos (app → celular e celular →
  app).
- Medir o tempo da 1ª sincronização numa conta com muitas conversas.
