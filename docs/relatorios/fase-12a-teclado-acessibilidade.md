# Fase 12a — Atalhos de teclado e verificação de acessibilidade: relatório

**Data:** 26/11/2026 · **Situação:** atalhos implementados e testados. A verificação automática de acessibilidade cobre
as telas novas das Fases 10 e 11.

## Atalhos (L08)

Valem na área de trabalho. "Ver os atalhos" (Ctrl+/ ou Configurações → Conversas) mostra a lista.

| Atalho | Ação |
|---|---|
| Ctrl+F | Pesquisar conversas |
| Ctrl+N | Nova conversa (abre Contatos) |
| Ctrl+Tab / Ctrl+Shift+Tab | Próxima / anterior conversa da lista, dando a volta nas pontas |
| Ctrl+E | Arquivar ou desarquivar a conversa aberta |
| Ctrl+Shift+U | Marcar como não lida ou lida |
| Ctrl+Shift+M | Silenciar por 8 horas, ou reativar |
| Ctrl+Shift+P | Fixar ou desafixar |
| Ctrl+W | Fechar a conversa |
| Ctrl+1 a Ctrl+5 | Conversas, Status, Chamadas, Comunidades, Contatos |
| Ctrl+, | Configurações |
| Ctrl+= / Ctrl+- / Ctrl+0 | Aumentar, diminuir e voltar ao tamanho normal da interface |
| Ctrl+L | Bloquear o app (com o bloqueio ligado) |
| Ctrl+/ | Ver os atalhos |

- **Ações sobre a conversa.** Arquivar, não lida, silenciar e fixar usam o estado que a lista mostra e passam pelo
  mesmo caminho do menu da conversa, que sincroniza com o celular.
- **Conferência.** Os atalhos seguem os do WhatsApp para Windows onde eles existem. A conferência com a lista oficial
  fica para a Fase 15.

## Acessibilidade

- **Teste automático.** Um teste novo monta telas reais, com o núcleo trocado por funções vazias, e falha se algum
  botão, campo ou diálogo ficar sem nome para o leitor de tela. As telas:
  - a janela de chamada em grupo com vídeo, sala de espera, reações e mão levantada;
  - a tela de desbloqueio;
  - a lista de atalhos.
- **Diálogos.** Os diálogos novos (atalhos, adicionar à chamada, bloquear contatos) fecham com Esc e têm
  `role="dialog"` com nome.

## Testes desta etapa

- **Vitest:**
  - tecla → ação, com cada tecla levando a uma ação só e sem atalhos repetidos;
  - próxima e anterior conversa, com a volta nas pontas;
  - os passos do zoom;
  - os nomes acessíveis nas três telas.
- **Pipeline completo.**

## Pendências da Fase 12

- **Idioma (L07):** tirar os textos do código e oferecer inglês.
- **Revisão visual:** animações, estados vazios e de erro, contraste e responsividade. Precisa de capturas do app, a
  fazer com o usuário presente.
- **Leitor de tela:** navegação por teclado na lista de conversas (setas) e anúncio de mensagens novas.
