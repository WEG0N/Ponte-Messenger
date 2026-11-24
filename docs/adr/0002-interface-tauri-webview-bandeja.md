# ADR 0002 — Interface: Tauri 2 + React, com WebView destruído na bandeja

**Status:** Aceito · **Data:** 23/11/2026 · **Evidência:** [S5](../../spikes/relatorios/S5-orcamento-ram.md)

## Contexto

O baixo consumo de RAM é prioridade. O app oficial (wrapper WebView2) tem relatos de mais de 1 GB. O Tauri também usa WebView2,
então a economia precisa vir da arquitetura, não da ausência de WebView.

## Decisão

1. Usar **Tauri 2 + React + TypeScript + Tailwind + shadcn/ui**. A interface é só uma projeção dos dados: não acessa rede nem guarda verdade de estado.
2. **Fechar para a bandeja destrói o WebView.** O núcleo Rust continua conectado, notificando e recebendo chamadas.
   A janela é recriada ao clicar na bandeja ou numa notificação.
3. Compilar sempre com a feature `custom-protocol` no perfil release, para embutir o frontend. Um teste E2E de fumaça no CI garante que a página carrega.
4. Medir a memória da **árvore inteira de processos** (app + `msedgewebview2.exe`) com o `tools/measure-tree.ps1`, e manter um orçamento por tela no CI.
5. A Fase 7 avalia manter o WebView **oculto** por alguns minutos antes de destruí-lo, para reabrir mais rápido.
   A decisão depende do custo em RAM medido.

## Alternativas consideradas

- **UI nativa em Rust (Slint, iced, egui, GPUI):** menos RAM, mas multiplicaria o esforço (texto rico, emoji, Lottie, vídeo, acessibilidade). Rejeitada.
- **Manter o WebView sempre vivo:** ~73 MB permanentes contra ~5 MB na bandeja. Rejeitada como padrão.

## Consequências

- Medições do protótipo S5 (3 execuções): janela aberta ~73 MB (7 processos); bandeja **5,1 MB** (os 6 processos WebView2 encerram);
  inicialização 0,77–1,05 s; reabrir da bandeja ~0,8 s.
- (−) Abrir pela bandeja ou por notificação custa ~0,8 s. Mitigação em estudo (item 5).
- (−) Os 73 MB são o piso, com UI mínima. A interface real vai crescer, e o orçamento no CI controla esse crescimento.
