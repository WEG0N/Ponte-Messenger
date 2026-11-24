# S5 — Orçamento de RAM do Tauri 2 + WebView2 e destruição do WebView na bandeja

**Resultado: ✅ VIÁVEL**, com folga sobre as metas · 23/11/2026

## Pergunta

1. Quanto custa, de verdade, uma janela Tauri 2 + React com WebView2, somando **todos** os processos?
2. Destruir o WebView ao ir para a bandeja libera mesmo os processos do WebView2, sem parar o núcleo Rust?
3. Quanto tempo leva para abrir o app e para reabri-lo a partir da bandeja?

## Ambiente

- Intel Core i7-9750H, 15,8 GB de RAM, SSD · Windows 10 IoT Enterprise LTSC 2021 (19044) · WebView2 Runtime 157.0.4341.60
- Tauri 2 (CLI 2.12.6, API 2.12.5), React 19.3.1, react-virtuoso 4.18.24, Vite 7.3.8. Build release com LTO, `opt-level="s"`
- Binário de 3,2 MB; bundle JS de 285 KB (91 KB gzip)

## Como foi testado

- App: [`spikes/s5-tauri-ram`](../s5-tauri-ram). É uma lista virtualizada de **5 000 conversas** paginada por comando Rust (200 por página).
  Tem um "núcleo" Rust que emite um batimento por segundo, com ou sem janela, e um ícone na bandeja.
  Os dados das conversas são **sintéticos** e servem só para medir renderização.
- Roteiro automático (`S5_AUTO=1`): 1ª pintura → 15 s ocioso → rola as 5 000 conversas → 15 s ocioso →
  **destrói o WebView** (bandeja) → 30 s → recria a janela → 15 s ocioso → sai.
  O app grava os marcos de fase em `phases.jsonl`.
- Medidor: [`tools/measure-tree.ps1`](../tools/measure-tree.ps1). Ele soma a **árvore inteira** de processos
  (`s5-tauri-ram.exe` + todos os `msedgewebview2.exe` filhos) a cada ~1,1 s. As métricas são *Working Set Private*
  (o que o Gerenciador de Tarefas mostra como "Memória"), *Private Bytes* (commit) e CPU.
  [`tools/summarize.py`](../tools/summarize.py) cruza as amostras com os marcos e descarta os 3 s iniciais de cada fase.
- **3 execuções** completas. Os dados brutos estão em `s5-tauri-ram/runs/run-{1,2,3}/`.

### Dois erros de medição corrigidos no caminho

1. **Frontend não embutido.** Compilando com `cargo build` sem a feature `custom-protocol`, o Tauri aponta para o
   servidor de desenvolvimento, e a página nunca carregava. Isso foi corrigido no `Cargo.toml` e entra como lição para o build do produto.
2. **Árvore de processos incompleta.** A 1ª versão do medidor contava só 2 processos, por causa de uma armadilha do PowerShell:
   um array de 1 item vira escalar, e `+=` soma os PIDs. Com isso, a 1ª rodada mostrou ~29 MB, um valor **falso e descartado**.
   O medidor agora usa coleções tipadas e encontra os 7 processos.

## Resultados (média das 3 execuções)

| Fase | Memória privada (MB) | Private bytes (MB) | CPU média | Processos |
|---|---|---|---|---|
| Janela aberta, lista inicial (ocioso) | **72,6** (70,7–73,5) | 153 | 0,10–0,21 % | 7 (1 app + 6 WebView2) |
| Após rolar as 5 000 conversas (ocioso) | **73,8** (71,8–75,1) | 155 | ≤ 0,25 % | 7 |
| **Bandeja: WebView destruído** | **5,1** | 6,5 | 0,00 % | **1** (só o app) |
| Janela recriada (ocioso) | **71,7** (70,8–72,7) | 150 | ≤ 0,08 % | 7 |

| Tempo | Execução 1 | Execução 2 | Execução 3 |
|---|---|---|---|
| Processo → 1ª pintura da UI (a frio) | 1 053 ms | 770 ms | 887 ms |
| Bandeja → janela recriada e pintada | 802 ms | 772 ms | 852 ms |
| Batimentos do núcleo durante os 30 s de bandeja | 30 | 30 | 30 |

Pico absoluto de memória privada em todas as execuções: **75,8 MB**.

## Comparação com as metas da análise

| Meta (§10.1 da análise) | Medido | Situação |
|---|---|---|
| Janela aberta, desconectado ≤ 130 MB | 72,6 MB | ✅ (o resultado é o piso: a UI do protótipo é mínima) |
| Na bandeja ≤ 60 MB | 5,1 MB (sem o motor WhatsApp) | ✅ (falta somar o núcleo conectado, que será medido no S2) |
| Inicialização a frio ≤ 1,5 s | 0,77–1,05 s | ✅ |
| CPU em repouso < 0,3 % | ≤ 0,25 % com janela; 0 % na bandeja | ✅ |

## Ressalvas (o que este protótipo NÃO mede)

- **A UI é mínima.** Tailwind, shadcn/ui, Lexical, fonte de emoji, avatares reais, imagens e mídia vão aumentar a memória do WebView.
  Os 72 MB são o **piso** da arquitetura, não a previsão final. Um orçamento por tela no CI (Fase 2) controla esse crescimento.
- **O núcleo é falso.** Os 5 MB na bandeja não incluem o whatsapp-rust conectado, o SQLite nem os caches.
  Essa soma vem do S2 (conta real) e do exemplo `connected_idle` da biblioteca.
- Durante as execuções havia uma compilação pesada em paralelo na máquina. A RAM não é afetada, mas os tempos podem ter piorado um pouco.
- Uma única máquina, com Windows 10. O Windows 11 e uma máquina modesta (4–8 GB) entram na Fase 13.

## Implicações para a arquitetura

- **Confirma** a estratégia de destruir o WebView na bandeja: os **6 processos do WebView2 encerram** e a memória cai de ~73 MB para ~5 MB.
  Reabrir custa ~0,8 s, aceitável para um clique no ícone da bandeja.
- Abrir uma conversa a partir de uma notificação (S6) também vai custar ~0,8 s quando o app estiver na bandeja.
  Para esconder essa espera, a Fase 7 deve testar duas variantes: manter o WebView **oculto** (sem destruir) por alguns minutos
  após fechar, ou pré-criar a janela ao receber uma notificação.
- Build do produto: `custom-protocol` sempre ligado no perfil release; o CI verifica que a página carrega (teste E2E de fumaça).

## Conclusão

**Viável.** A combinação Tauri 2 + WebView2 cabe com folga no orçamento, e a destruição do WebView na bandeja funciona como
a arquitetura previa: libera toda a memória do WebView, enquanto o núcleo segue ativo.
