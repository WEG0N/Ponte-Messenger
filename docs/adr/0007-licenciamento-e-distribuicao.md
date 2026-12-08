# ADR 0007 — Licenciamento e distribuição

**Status:** Aceito · **Data:** 23/11/2026 · **Evidência:** [L1](../../spikes/relatorios/L1-licenca-cadeia-criptografica.md)

## Contexto

A distribuição será, a princípio, pessoal e privada, com arquitetura preparada para uma eventual distribuição pública.
A distribuição pública depende de revisão jurídica, de análise de licenças e da avaliação dos termos do WhatsApp.
O whatsapp-rust carregou código AGPL-3.0 da Signal até 05/11/2026. O código atual o substituiu, mas a reescrita não é "clean-room".

## Decisão

1. **Uso pessoal e privado** até haver parecer jurídico.
2. **Nunca** depender de whatsapp-rust ≤ v0.7.0 (ADR 0001).
3. **`cargo-deny` no CI**, com lista de licenças permissivas, mais uma verificação que falha o build se aparecer `AGPL`, `GPL` ou
   `Signal Messenger` em qualquer fonte de dependência.
4. **`cargo-about`** gera a tela de licenças de terceiros (Configurações → Sobre).
5. Antes de qualquer distribuição pública, escolher uma das saídas: (a) parecer jurídico aceitando a reescrita;
   (b) licenciar o Ponte como **AGPL-3.0**; (c) auditoria de proveniência do `wacore-libsignal`.
6. **Identidade própria:** o nome não contém "WhatsApp", e ícone, paleta, sons e emojis são próprios. O aviso de não afiliação com a Meta
   aparece na vinculação e em "Sobre". O Ponte não usa a Microsoft Store.
   Exceção decidida pelo usuário na 0.1.13: a paleta opcional **Clássico** usa as cores do app oficial. A padrão segue a Sálvia,
   e nome, ícone e papel de parede continuam próprios.

## Consequências

- O aviso sobre as versões publicadas foi registrado upstream
  ([comentário na #1828](https://github.com/oxidezap/whatsapp-rust/issues/1828#issuecomment-7117442483)).
- Item 5 resolvido pelo [ADR 0012](0012-distribuicao-agpl-com-codigo-fonte.md) (26/11/2026): saída (b), com o programa
  distribuído sob a AGPL-3.0 e o código-fonte completo de cada versão.
