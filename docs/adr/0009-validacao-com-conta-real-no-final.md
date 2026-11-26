# ADR 0009 — Validação com conta real do WhatsApp só na fase final

**Status:** Aceito (decisão do usuário em 23/11/2026) · **Data:** 23/11/2026

## Contexto

A organização aprovada previa dois protótipos com conta real como portão da Fase 1: S2 (mensagens) e S3c (chamada real).
O usuário decidiu que tudo que depende de números reais do WhatsApp será testado **só no final**, com o programa pronto e instalado.

## Decisão

1. **S2 e S3c deixam de ser portões da Fase 1.** Passam a ser **riscos aceitos e documentados**, validados numa campanha de homologação na fase final.
2. Durante o desenvolvimento, a validação usa o que não precisa de conta:
   - a suíte da biblioteca (7 834 testes) num runner Windows;
   - testes de integração do Ponte com um **motor simulado** que implementa `WaEngine` (ADR 0001) e reproduz eventos gravados das fixtures da biblioteca;
   - testes de propriedade do materializador (ordem, duplicatas, mutações pendentes);
   - os testes acústicos e de áudio locais (ADR 0005, ADR 0006).
3. A **campanha final de homologação** usa um número dedicado vinculado ao app. A conta pessoal entra só como contato do outro lado: o app nunca se vincula a ela nem a lê. Revisto em 26/11/2026, porque o usuário só tem um número de teste; antes eram dois números dedicados e cobre o roteiro do S2,
   a chamada real (S3c), as 29 verificações manuais da matriz de paridade e a validação de cada linha da matriz.
4. As ferramentas `spikes/s2-mensagens` e `voip-cli` ficam prontas para servir de diagnóstico na campanha.

## Riscos aceitos

| Risco | Impacto se acontecer no final | Mitigação desde já |
|---|---|---|
| Interoperabilidade do MLow no Windows | Chamadas sem áudio ou com áudio ruim | Preferir Opus em 1:1 (ADR 0006); acompanhar #2111 |
| `signal_flush` no Windows (retry) | Estado Signal gravado com atraso após falhas | Investigar com o mantenedor; teste de durabilidade com motor simulado |
| Diferenças entre o motor simulado e o servidor real | Retrabalho no `sync` ou no `wa-adapter` | Fixtures reais da biblioteca; `wa-adapter` fino |
| Restrições da conta (ban temporário, 463) | Campanha interrompida | Números dedicados; nenhuma automação de envio em massa |
| Paridade presumida e não confirmada (29 itens 🔎) | Telas a mais ou a menos | Construir só o que está confirmado; o 🔎 fica atrás de feature flag até a campanha |

## Consequências

- (+) O desenvolvimento não depende de contas de teste.
- (−) Defeitos de interoperabilidade aparecem tarde. O cronograma reserva uma **fase de estabilização** depois da campanha final.
