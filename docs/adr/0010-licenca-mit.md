# ADR 0010 — Licença do código do Ponte Messenger: MIT

**Situação:** Aceito (25/11/2026, decisão do usuário)

## Contexto

O código era marcado como privado (`LicenseRef-Ponte-Private`). O usuário quer poder distribuir o app gratuitamente
e escolheu a licença MIT.

O app depende do whatsapp-rust (MIT, commit fixado acima da v0.7.0). A cadeia criptográfica dele foi reescrita a
partir do libsignal, que é AGPL-3.0, e a reescrita não foi feita de forma totalmente independente (análise da Fase 1).
Se essa parte for considerada derivada do libsignal, o **programa distribuído** (o binário com todas as dependências)
precisa cumprir a AGPL-3.0.

## Decisão

- O código do Ponte Messenger (este repositório, fora de `vendor/`) é licenciado sob **MIT**: arquivo `LICENSE`,
  `license = "MIT"` no workspace Rust e `"license": "MIT"` no frontend.
- Titular: **WEG0N**. Pode ser trocado pelo nome civil do autor antes da primeira distribuição.
- As dependências mantêm as próprias licenças. O `cargo-deny` continua aceitando só licenças permissivas.

## Consequências

- A MIT é compatível com a AGPL: o código MIT pode fazer parte de um programa distribuído sob AGPL.
- **Antes da distribuição pública, uma destas condições precisa valer:**
  1. **Código-fonte completo publicado**, junto com o binário. Isso cumpre a AGPL caso ela se aplique à cadeia
     criptográfica. É o caminho recomendado, porque já combina com distribuir de graça.
  2. **Ou** um parecer jurídico concluindo que a AGPL não se aplica.
- A distribuição também depende da avaliação dos termos de uso do WhatsApp, que não muda com a licença (ver o
  relatório de análise).
- Na Fase 14, o instalador passa a incluir um arquivo com as licenças de todas as dependências.
- **Escolhida a condição 1** no [ADR 0012](0012-distribuicao-agpl-com-codigo-fonte.md) (26/11/2026).
