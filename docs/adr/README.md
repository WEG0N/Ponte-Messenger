# Registros de decisão de arquitetura (ADRs)

Cada ADR registra uma decisão, o contexto, as alternativas e as evidências que a sustentam.
Status possíveis: **Proposto**, **Aceito**, **Substituído**. Os ADRs 0001–0009 foram aceitos em 23/11/2026.

| ADR | Decisão | Status | Evidência principal |
|---|---|---|---|
| [0001](0001-motor-whatsapp-rust.md) | Motor de conexão: whatsapp-rust fixado em commit, atrás de `WaEngine` | Aceito | S1, L1 |
| [0002](0002-interface-tauri-webview-bandeja.md) | Interface Tauri 2 + React; WebView destruído na bandeja | Aceito | S5 |
| [0003](0003-persistencia-sqlcipher-dpapi.md) | Persistência cifrada: SQLCipher + chave mestra protegida por DPAPI | Aceito | S4 |
| [0004](0004-notificacoes-winrt.md) | Notificações: WinRT direto, AUMID por registro, ativador COM | Aceito | S6 |
| [0005](0005-cancelamento-de-eco-windows-dsp.md) | Cancelamento de eco: Windows Voice Capture DSP + estimador de atraso | Aceito | S3a, S3b |
| [0006](0006-pipeline-de-audio-e-codecs.md) | Pipeline de áudio de chamada: cpal/WASAPI, MLow/Opus da biblioteca | Aceito | S1, S3b |
| [0007](0007-licenciamento-e-distribuicao.md) | Licenciamento e distribuição: uso pessoal; verificação de licenças no CI | Aceito | L1 |
| [0008](0008-ambiente-de-build.md) | Ambiente de build: toolchain fixada, caminho ASCII, cache do OpenSSL | Aceito | S1, S4 |
| [0009](0009-validacao-com-conta-real-no-final.md) | Validação com conta real do WhatsApp só na fase final | Aceito | — |
| [0010](0010-licenca-mit.md) | Licença do código: MIT | Aceito | — |
| [0011](0011-reduzir-risco-de-restricao.md) | Medidas para reduzir o risco de restrição da conta | Aceito | — |
| [0012](0012-distribuicao-agpl-com-codigo-fonte.md) | Distribuição pública sob a AGPL-3.0, com o código-fonte completo | Aceito | L1 |
