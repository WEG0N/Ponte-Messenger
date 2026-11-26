# Fase 12c — Erros e avisos traduzidos, setas na lista de conversas: relatório

**Data:** 26/11/2026 · **Situação:** implementado e testado.

## O que funciona

- **Mensagens de erro do núcleo em inglês.**
  - **Quais:** as 147 mensagens que o núcleo (Rust) mostra ao usuário, como "sem conexão com o WhatsApp" ou
    "muitas tentativas: espere 30 s".
  - **Quando:** são traduzidas na hora de aparecer, quando a interface está em inglês.
  - **Com partes variáveis:** casam pelo molde ("falha do motor: {0}"), e a parte de dentro também é traduzida
    (por exemplo, "engine failure: no connection to WhatsApp").
  - **Mensagem desconhecida:** aparece como veio.
- **Avisos do Windows no idioma da interface.** Os botões e textos fixos (Responder, Enviar, Marcar como lida,
  Atender, Recusar, "N mensagens novas", "Nova mensagem"), os tipos de chamada e os nomes padrão ("Grupo",
  "Chamada de …"). A interface informa o idioma ao núcleo quando abre.
- **Setas na lista de conversas.**
  - **Como:** a partir da busca ou da própria lista, ↓ e ↑ abrem a conversa seguinte e a anterior, parando nas pontas,
    e a lista acompanha a rolagem.
  - **Leitor de tela:** a lista é focável e tem nome ("Lista de conversas (setas para navegar)").

## Como funciona

- **Lista do núcleo.** `tools/core-messages.py` lê o código Rust, fora dos testes, e gera
  `apps/desktop/src/generated/core-messages.json`. Ele pega:
  - as mensagens de `#[error]`, `Err(…)`, `Rejected(…)` e `ok_or(…)`;
  - os textos marcados com `// texto da interface`.
- **Tradução.** Fica em `apps/desktop/src/locales/en-core.json`. Na tela, `errorText(e)` substitui `String(e)` nos 78
  lugares que mostram erros.
- **Avisos.** Os textos fixos do núcleo ficam em `ui_lang.rs`, com o comando `set_ui_language`.

## Testes desta etapa

- **Vitest:**
  - toda mensagem do núcleo tem tradução, com os mesmos marcadores;
  - erro fixo, erro com número e erro dentro de erro traduzidos; erro desconhecido intacto;
  - setas param nas pontas.
- **Rust:** os textos fixos dos avisos e "N mensagens novas" nos dois idiomas.
- **Pipeline completo.**

## Para manter

- **Ao mudar mensagens de erro no Rust:** rode `python tools/core-messages.py` e traduza as novas em `en-core.json`.
  O teste falha se faltar alguma.
- **Ao criar texto novo na interface:** rode `node ../../tools/i18n-extract.cjs` dentro de `apps/desktop`.

## O que fica da Fase 12

- **Revisão visual:** animações, estados vazios e de erro, contraste e responsividade. Precisa de capturas do app,
  com o usuário presente.
- **Frases partidas:** juntar as que a conversão partiu em volta de valores, nas telas mais vistas.
