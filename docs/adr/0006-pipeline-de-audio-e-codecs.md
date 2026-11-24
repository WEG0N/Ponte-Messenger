# ADR 0006 — Pipeline de áudio de chamada: cpal/WASAPI e codecs da biblioteca

**Status:** Aceito · **Data:** 23/11/2026 · **Evidências:** [S1](../../spikes/relatorios/S1-build-windows.md), [S3](../../spikes/relatorios/S3-chamadas.md)

## Contexto

A pilha `voip` da biblioteca faz sinalização, relay, E2E-SRTP e os codecs (MLow em Rust e Opus via libopus). O app fornece e consome
PCM i16 mono a 16 kHz em quadros de 60 ms (`AudioSource`/`AudioSink`). No Windows, 3 testes do MLow falham por diferenças numéricas
de ponto flutuante, provavelmente da libm da plataforma.

## Decisão

1. Captura e reprodução via **`cpal` (WASAPI)**, com reamostragem para 16 kHz no núcleo. As threads de áudio rodam com prioridade MMCSS
   e funcionam sem janela (ADR 0002).
2. Ordem de processamento na captura: microfone, AEC (ADR 0005, a 16 kHz), `AudioSource` da biblioteca. Na reprodução:
   `AudioSink`, referência para o AEC, alto-falante.
3. Usar os codecs da biblioteca (`voip-mlow` + `voip-libopus`). **Preferir Opus em chamadas 1:1** quando a negociação permitir,
   até que o MLow no Windows seja validado em chamada real (ADR 0009) ou corrigido upstream (crate `libm`, issue #2111).
4. A troca de dispositivo a quente e a enumeração ficam no crate `voip`; a interface só envia a escolha.

## Consequências

- Validado no S3b: o loopback microfone → Opus → SRTP → alto-falante funciona no Windows sem erros (800 quadros),
  com 0,9 % de um núcleo e 2,2 MB de memória privada.
- (−) **Risco aceito:** a interoperabilidade do MLow no Windows só será conhecida na campanha final com conta real.
  Se falhar, as alternativas são Opus, a correção upstream ou um patch local com `libm`.
- Vídeo (Media Foundation H.264), câmera e tela (Windows.Graphics.Capture) seguem a análise e não foram prototipados na Fase 1.
