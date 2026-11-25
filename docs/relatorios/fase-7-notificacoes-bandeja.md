# Fase 7 — Notificações e bandeja: relatório

**Data:** 25/11/2026 · **Situação:** implementada e conferida com o motor simulado. A validação com mensagens reais fica
para a Fase 15.

## O que funciona

- **Avisos do Windows (M01):** o app é registrado no Windows (AUMID `PonteMessenger.App`, nome e ícone).
  - Cada conversa tem um aviso próprio, que se atualiza a cada mensagem, com remetente, prévia e, quando há mais de uma,
    "N mensagens novas".
  - Pelo aviso dá para **responder** (a resposta segue pela fila de saída e a conversa fica lida), **marcar como lida**
    ou clicar para **abrir a conversa**. O clique também funciona com a janela fechada na bandeja: a conversa abre
    quando a janela termina de carregar.
- **Quando não avisa:** conversa silenciada, conversa arquivada, mensagem desta conta, e a conversa que está aberta com
  a janela em foco. Ler a conversa tira o aviso da central de avisos.
- **Contador (M02, M03):** conversas não lidas no título da janela ("(3) Ponte Messenger"), na dica do ícone da bandeja
  e como um ponto no ícone da barra de tarefas.
- **Segurança do aviso:** o texto das mensagens é escapado no XML; nada que chega numa mensagem vira marcação do aviso
  (teste dedicado).

## Medições

- **Memória só na bandeja (janela fechada, WebView destruído): 11,0 MB** em 1 processo.
- **Fumaça com a janela aberta:** 1ª pintura 1,16 s, 106 MB.
- **Prova do aviso:** `tools/toast-check.ps1` abre o app só na bandeja com o roteiro simulado `incoming` e fotografa
  o aviso (`docs/visual/aviso-windows.png`).

## Correção encontrada pela prova

O resumo de uma conversa (`chat_summary`, da Fase 5c) juntava o filtro da conversa com um `WHERE` que tem `OR`, sem
parênteses, e podia devolver outra conversa. Isso afetava o aviso (remetente errado) e "abrir conversa" pelos contatos
e pela nova conversa. Corrigido, com teste de regressão.

## Pendências

- Foto do remetente no aviso.
- Aviso de chamada (Fase 10).
- Abrir o app fechado (processo encerrado) por um aviso antigo: precisa do ativador COM, registrado pelo instalador
  (Fase 14).
- Respeitar o "Não perturbe" do Windows (M08): o próprio Windows segura os avisos no modo Foco. Falta conferir na
  campanha real.
- Configurações de notificação (prévia, som, por conversa) na Fase 11.
