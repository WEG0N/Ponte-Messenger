# ADR 0001 — Motor de conexão: whatsapp-rust fixado em commit, atrás de `WaEngine`

**Status:** Aceito · **Data:** 23/11/2026 · **Evidências:** [S1](../../spikes/relatorios/S1-build-windows.md), [L1](../../spikes/relatorios/L1-licenca-cadeia-criptografica.md)

## Contexto

O Ponte precisa de uma implementação do protocolo do WhatsApp (multi-dispositivo, Signal, app-state, mídia, chamadas)
sem Node.js nem navegador externo. A análise comparou whatsapp-rust e Baileys. Só o whatsapp-rust tem pilha de chamadas.
A biblioteca está em pré-1.0, declara o Windows como "não qualificado", e todas as releases publicadas (≤ v0.7.0) contêm código AGPL-3.0.

## Decisão

1. Usar o **whatsapp-rust** como motor, em processo, sem sidecar.
2. **Fixar por commit**, nunca por versão publicada. O commit inicial é `113f86afb51e4fea60750cef9bdb2dc24890b27d` (main, 23/11/2026),
   posterior ao `1017f263`, que removeu o código AGPL herdado.
3. Usar o código-fonte vendorizado em `vendor/whatsapp-rust`, com checkout em LF (`core.autocrlf=false`), mais um espelho próprio do repositório.
4. Só o crate `wa-adapter` importa a biblioteca. O resto do sistema usa tipos de domínio e o trait `WaEngine`,
   que permite trocar o motor sem reescrever serviços, persistência e interface.
5. Toda atualização do commit fixado passa por PR dedicado. O PR roda a suíte de testes da biblioteca num runner Windows e
   compara o resultado com a lista de falhas conhecidas (ver S1). Uma falha nova bloqueia a atualização.

## Alternativas consideradas

- **Baileys como processo separado (Node.js):** sem chamadas, mais RAM, runtime extra. Rejeitada na análise.
- **Versão publicada no crates.io (0.7.0):** contém 31 arquivos AGPL-3.0-only declarados como MIT. Rejeitada.
- **Fork permanente com mudanças próprias:** só se o upstream recusar correções necessárias. Hoje não é necessário.

## Consequências

- (+) Recursos amplos, incluindo chamadas. A suíte da biblioteca passa no Windows: 7 834 aprovados, 10 falhas analisadas.
- (+) Mudanças de API ficam contidas no `wa-adapter`.
- (−) Dependência de um mantenedor principal. Mitigações: espelho do repositório, conhecimento interno do código e `WaEngine`.
- (−) Três diferenças reais no Windows estão abertas upstream ([oxidezap/whatsapp-rust#2111](https://github.com/oxidezap/whatsapp-rust/issues/2111)):
  numérica do MLow, `signal_flush` e download em modo append. O Ponte evita o modo append. As outras duas são acompanhadas pelo ADR 0006 e pelo ADR 0009.
