# Fase 12b — Idioma da interface (português e inglês): relatório

**Data:** 26/11/2026 · **Situação:** a interface inteira está em português e inglês, com teste de cobertura. As
mensagens de erro do núcleo (Rust) e os avisos do Windows continuam em português; ficam para a próxima etapa.

## O que funciona (L07)

- **Escolha.** Em Configurações → Aparência → Idioma: "Seguir o Windows" (o padrão), "Português (Brasil)" ou
  "English".
  - **Seguir o Windows:** Windows em português → português; qualquer outro idioma → inglês.
  - **Trocar:** recarrega a janela, para que listas e rótulos calculados na abertura também mudem. A escolha é deste
    computador.
- **Datas, horas e números** saem no formato do idioma escolhido ("Ontem/Yesterday", "1,5 mil/1.5K", datas por
  extenso).
- **Sem tradução:** se faltar alguma, aparece o português, nunca uma chave vazia. O teste impede que isso chegue a
  uma versão.

## Como funciona

- **O português é a própria chave** (como no gettext). O código continua legível em português, e o inglês fica em
  `apps/desktop/src/locales/en.json`, com 651 textos.
- **`t("Chamada com {0}", { 0: nome })`** troca os marcadores. `plural(n, um, vários)` escolhe a forma pela
  quantidade.
- **Conversão automática (`tools/i18n-codemod.cjs`).** Usa o compilador TypeScript para achar só o que é texto de tela:
  - texto no JSX;
  - rótulos acessíveis, dicas e campos;
  - textos renderizados, mensagens de erro e mapas de rótulos.

  Classes CSS, chaves, tipos e listas de fontes ficam de fora. Dos 805 trechos convertidos, quatro listas de fontes
  CSS foram desfeitas à mão, e oito textos que a conversão não pegou foram envolvidos à mão.
- **Catálogo (`tools/i18n-extract.cjs`).** Mantém o catálogo em dia: acrescenta as chaves novas, tira as que não são
  mais usadas e, com `--check`, falha se faltar tradução.

## Testes desta etapa

- **Cobertura:** lê todo o código da interface e falha se algum texto em `t()` ou `plural()` não tiver tradução para o
  inglês, ou se os marcadores `{…}` não forem os mesmos nas duas línguas.
- **Tradução:** troca de marcadores e queda para o português quando falta o texto.
- **Idioma do Windows:** `pt-BR` e `pt-PT` → português; `en-US` e desconhecido → inglês.
- **Plural.**
- **Os demais testes rodam em português**, o idioma de origem, qualquer que seja o idioma do computador
  (`src/test-setup.ts`).
- **Pipeline completo.**

## Pendências

- **Mensagens de erro do núcleo (Rust):** cerca de 70 textos fixos, mostrados como vieram. Caminho previsto: códigos de
  erro estáveis no núcleo, traduzidos na interface.
- **Avisos do Windows:** "Nova mensagem", "N mensagens novas" e os botões do aviso de chamada.
- **Revisão do inglês:** frases que a conversão partiu em pedaços em volta de valores (por exemplo, "Chamada de" +
  nome) ficaram traduzidas pedaço a pedaço. Vale juntar em frases inteiras com marcadores nas telas mais vistas.
