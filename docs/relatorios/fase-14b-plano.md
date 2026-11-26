# Fase 14b — Lacunas de paridade e pendências: plano mestre

**Data:** 26/11/2026 · **Pedido do usuário:** "faça os 3 lotes e as pendências que ficaram para trás", antes de publicar a
0.1.0. A publicação (repositório público e `gh release`) espera o fim desta fase e a confirmação do usuário.

## Como seguir

- **Ordem:** a da lista. Cada item vira código, testes (Rust e vitest), textos traduzidos (`node ../../tools/i18n-extract.cjs`
  e `en.json`) e a linha da matriz atualizada.
- **Commits por grupo**, com o pipeline completo (`bash target/logs/p10c.sh`) antes de cada um.
- **Marcação:** [ ] a fazer · [x] feito (commit) · [~] feito em parte (motivo).
- **Regras de sempre:**
  - Motor simulado para tudo que precisa de rede; dados fictícios só nele.
  - Nada de botão sem função.
  - Limitação da biblioteca fica documentada, não fingida.

## Lote 1 — uso diário

- [x] **C28 Emojis:** seletor de emojis no compositor (categorias, busca, recentes).
- [ ] **D10 Enviar figurinhas:** seletor com recentes e favoritas, figurinhas recebidas reaproveitadas e envio de WebP.
  Lottie (animadas) é só exibição.
- [ ] **E04 Dados do contato:** painel lateral da conversa 1:1 (foto, nome, recado, número, mídia, links e documentos
  (D15), grupos em comum, mensagens temporárias, bloquear, denunciar (E10)).
- [ ] **D15 Mídia, links e documentos:** galeria por conversa (também no painel do grupo).
- [ ] **C17 Enquetes:** criar, votar, ver resultados, receber.
- [ ] **C15 Mensagens temporárias:** por conversa (24 h, 7 d, 90 d), expiração local e aviso no topo.
- [ ] **C16 Visualização única:** receber (abrir uma vez) e enviar.
- [ ] **C11 Fixar mensagem:** fixar e desafixar (24 h, 7 d, 30 d), com faixa no topo da conversa.
- [ ] **C22 Seleção múltipla:** encaminhar, apagar, copiar e favoritar várias.
- [ ] **C04 Responder em privado** (mensagem de grupo → conversa 1:1).
- [ ] **B12 Mensagem para si mesmo:** a conversa própria no topo da lista.
- [ ] **C24 Contato (vCard):** exibir e enviar contato.
- [ ] **C25 Localização:** exibir (mapa estático ou link) e localização em tempo real como texto.
- [ ] **C31 Carregar histórico antigo:** pedir mais histórico ao celular.
- [ ] **C19 Prévia de links:** gerar ao enviar (busca HTTP limitada no núcleo, respeitando K08) e exibir ao receber.

**Pendências de mensagens e conversas:**

- [ ] Clicar na resposta leva à mensagem original (C03).
- [ ] Fila offline também para reagir, editar e apagar.
- [ ] Ler reações e favoritas vindas do histórico.
- [ ] Juntar a mesma pessoa por LID e número (conversas duplicadas).
- [ ] Paginar a lista de conversas no IPC.
- [ ] Durabilidade dos blocos de histórico.

**Pendências de grupos, comunidades, canais e status:**

- [ ] Trocar a foto do grupo (recorte 640×640, como o perfil).
- [ ] Menções nas legendas de mídia.
- [ ] "Apagada por um admin".
- [ ] Mídia nas publicações de canais.
- [ ] Foto da comunidade e criar grupo dentro da comunidade.
- [ ] Nome da comunidade na lista de conversas.
- [ ] Status: publicar de voz e tocar áudio; mudar a privacidade pelo Ponte; recibo de leitura respeitando K04.

## Lote 2 — menos frequente

- [ ] **D04 GIFs:** receber e reproduzir, e enviar GIF do disco. Sem busca em serviços de terceiros.
- [ ] **D02 Álbuns:** agrupar fotos seguidas e enviar várias como álbum.
- [ ] **D13 Editor antes de enviar:** recortar, girar, desenhar e texto.
- [ ] **D14 Câmera do PC:** tirar foto e gravar vídeo pela webcam (reaproveitando a captura das chamadas).
- [ ] **D11 Criador de figurinhas:** a partir de uma imagem, com recorte e texto, gerando WebP 512×512.
- [ ] **B09 Favoritos e B08 Listas personalizadas.**
- [ ] **B10 Conversas trancadas:** pasta protegida pelo bloqueio do app.
- [ ] **C18 Eventos:** exibir e responder; criar em grupos.
- [ ] **E06 Adicionar e editar contato pelo desktop.**
- [ ] **E07 Código de segurança:** número e QR para conferir.
- [ ] **E10 Denunciar** (contato, grupo e mensagem).
- [ ] **M08 Não perturbe:** conferir o modo Foco do Windows e silenciar tudo por um tempo.
- [ ] **M06 Compartilhar do Windows:** destino de compartilhamento ou "Enviar para".
- [ ] **M04 Atalhos globais**, com o app em segundo plano.
- [ ] **Pendências de avisos e configurações:**
  - foto do remetente no aviso;
  - abrir o app fechado por um aviso antigo (ativador COM no instalador);
  - papel de parede;
  - substituição de emoji;
  - download automático (D16) e mídia expirada no servidor;
  - teste de microfone e câmera;
  - editar a lista "Meus contatos, exceto…".
- [ ] **Pendências de chamadas:**
  - trocar dispositivo durante a chamada;
  - indicador de quem fala;
  - escolher janela ou monitor para compartilhar;
  - 720p a 30 qps (se a CPU permitir);
  - cancelar a espera de aprovação.

## Lote 3 — empresas e raros

- [ ] **E09 Perfil comercial** (exibir) e **C26 Mensagens de empresas** (botões e listas).
- [ ] **C32 Respostas rápidas e etiquetas** (Business).
- [ ] **E08 Nomes de usuário** (exibir e buscar por usuário).
- [ ] **C23 Tradução de mensagens** (local, se houver modelo livre adequado; senão, documentar).
- [ ] **F11 Etiquetas de membro.**
- [ ] **A09 Passkey** e **A10 Várias contas.**
- [ ] **J09 Transferir chamada entre aparelhos** (documentar se a biblioteca não permitir).

## Antes de publicar

- [x] Corrigir o `CHANGELOG.md` para listar só o que existe.
- [x] Janela "O que há de novo" na 1ª abertura de cada versão nova, com as notas do `CHANGELOG.md`
  (`tools/changelog.cjs` na compilação). Na instalação nova, não aparece.
  - [ ] Notas em inglês: uma seção traduzida por versão (hoje só em português).
- [ ] Pipeline completo, revisão visual das telas novas e o pacote de fontes conferido.
