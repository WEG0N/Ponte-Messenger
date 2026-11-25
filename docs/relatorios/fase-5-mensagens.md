# Fase 5 — Mensagens: relatório

**Data:** 25/11/2026 · **Situação:** implementada e testada sem conta real. A validação com conta real (todas as
linhas C) fica para a Fase 15 (ADR 0009).

Durante a fase, o app ganhou o nome **Ponte Messenger** e um visual novo, com três paletas verdes (Sálvia é a padrão)
escolhidas na primeira abertura. O visual está descrito no fim deste relatório.

## 1. Itens da matriz cobertos

| ID | Funcionalidade | Implementação | Validação nesta fase |
|---|---|---|---|
| C01 | Enviar/receber texto | Fila de saída persistente com id definitivo gerado antes do envio e reaproveitado nas novas tentativas; sai da fila só com o ACK do servidor | **10 000 mensagens** com 5 % de falhas de envio, 5 % de ACKs perdidos e 6 quedas de rede: **0 perdas e 0 duplicatas** (636 reenvios com o mesmo id) |
| C02 | Formatação | Negrito, itálico, tachado, código, monoespaçado, listas e citação, com as regras de fronteira do app oficial | 8 testes do analisador |
| C03 | Responder | Citação (id, autor, prévia) enviada como `contextInfo` e mostrada no balão | Teste do materializador; falta pular até a original (C33) |
| C06 | Editar | Até 15 minutos, só texto próprio; "Editada"; a busca passa a achar o texto novo | Regras testadas no núcleo e na interface |
| C07 | Apagar para mim | A mensagem some e não volta, mesmo se o histórico a reenviar | Teste do materializador |
| C08 | Apagar para todos | Até 2 dias, só mensagens próprias; **o conteúdo sai do disco** e do índice de busca | Teste, inclusive quando a ordem de apagar chega antes da mensagem |
| C09 | Reações | Seis reações rápidas, trocar e remover; contagem e "minha" | Teste; falta "quem reagiu" e o seletor completo |
| C12 | Favoritas | Favoritar/desfavoritar, sincronizado pelo app-state | Teste; falta a tela de favoritas |
| C13 | Recibos | Relógio, ✓, ✓✓ e ✓✓ destacado em conversas diretas; só avança | Teste com recibos fora de ordem; grupos e "Dados da mensagem" na Fase 8 |
| C14 | Digitando | Enviado (com intervalo) e recebido; some em 25 s | Testes |
| C29, C30 | Busca | Índice FTS5 dentro do banco cifrado, mantido por gatilhos; sem acentos; prefixo; trecho com destaque | Testes e medição (§3) |
| B05 | Marcar como lida ao abrir | Confirmação de leitura quando a conversa está aberta e a janela em foco | — |
| B11 | Rascunhos | Por conversa, sobrevive a reinício | Teste |
| B13 | Nova conversa | Por número (confere se tem WhatsApp) ou pelo contato | Motor simulado |

## 2. Decisões de arquitetura

- **Idempotência do envio.** O id é gerado pelo motor e gravado junto com a mensagem pendente, numa transação, antes
  de qualquer envio. Reenviar (ACK perdido, queda, reinício) usa o mesmo id, que o destinatário descarta se repetido.
  Sem conexão, nada conta como tentativa. Depois de 10 falhas, a mensagem mostra "Não enviada. Tentar de novo".
- **Interações em tabelas próprias.** Reações, edições, apagadas, apagadas-para-mim e favoritas ficam em tabelas
  separadas, porque podem chegar antes da mensagem. Regras: o mais recente vence; interação sobre mensagem apagada é
  descartada; apagar remove reações, edição e favorita. O teste de propriedade (ampliado) prova a convergência em
  **10 000 sequências** embaralhadas e repetidas.
- **LID e número.** Conversas endereçadas pelo LID passam a usar o número quando o mapeamento é conhecido (histórico
  e biblioteca). Assim, a mesma pessoa não vira duas conversas.
- **Banco com vários gravadores.** O motor, a fila de saída e a interface gravam ao mesmo tempo. Transações
  `IMMEDIATE` e espera de 15 s eliminaram "database is locked".
- **Regras do app oficial no núcleo.** Os prazos de editar e apagar, as ações permitidas só em mensagens próprias e a
  proibição de agir sobre mensagem pendente são conferidos no núcleo. A interface só esconde o que não vale.

## 3. Testes e medições

- **Rust (workspace):** todos aprovados (sincronização 33, adaptador 11, app 7, motor simulado 6, demais crates).
  Clippy sem avisos; formatação ok.
- **Teste de propriedade:** 10 000 sequências aprovadas, incluindo recibos, falhas de envio, reações, edições,
  apagadas e favoritas.
- **Frontend:** 22 testes (formatação, tema, atividade, ações da mensagem, status).
- **Desempenho** (release, banco cifrado, 5 000 conversas × 20 mensagens = 100 000 mensagens): materializar 110 715 fatos em ~21–30 s; lista em 14–19 ms (90 % lidas); página de mensagens < 1 ms; **busca em 100 000 mensagens: 9,6 ms** (termo específico) e **14,5 ms** (termo presente em quase todas). Meta da busca (< 100 ms) atingida. A materialização ficou ~4× mais lenta que na Fase 4 por causa do índice de busca e das checagens de interações; continua dentro da meta da 1ª sincronização (< 60 s com 1 000 conversas), e o cache de consultas preparadas fica para a Fase 13.
- **Fumaça (release, motor simulado):** 1ª pintura **1,25–1,34 s**, memória **79–90 MB** (orçamento 130 MB), banco cifrado.

## 4. Limitações conhecidas

- Grupos: a mensagem fica em ✓; ✓✓ e lida dependem da lista de participantes (Fase 8). Apagar para todos como
  administrador também fica para a Fase 8.
- Sem conexão, reagir, editar e apagar dão erro na hora: só o envio de mensagens tem fila.
- Responder ainda não leva até a mensagem original ao clicar (C33). Também faltam encaminhar (C05), menções (C10),
  fixar mensagem (C11), mensagens temporárias (C15), enquetes (C17) e seleção múltipla (C22). Essas linhas continuam
  ⬜ na matriz.
- Reações e favoritas vindas do histórico (não do app-state) ainda não são lidas.

## 5. Visual (Ponte Messenger)

- **Estrutura:** barra lateral de ícones, lista e conversa em tela cheia.
- **Ícones:** desenhados para o projeto, sem emojis. A marca é um arco de ponte sobre a água.
- **Paletas:** três verdes (Sálvia, padrão; Floresta; Esmeralda), cada uma em claro e escuro, sem os tons do WhatsApp
  (há teste que garante isso). A escolha é feita na primeira abertura e pode ser mudada em Configurações.
- **Capturas de revisão:** `docs/visual/`, geradas por `tools/screenshots.ps1`.

## 6. Pendências para a Fase 15

Enviar e receber com o celular de teste:

- texto e formatação;
- respostas, reações, edições, apagadas e favoritas nos dois sentidos;
- recibos nas duas direções;
- "digitando";
- nova conversa por número;
- queda de rede durante o envio.
