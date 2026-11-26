# Fase 10c — Em grupo: vídeo, tela, reações, mão levantada e links de chamada: relatório

**Data:** 26/11/2026 · **Situação:** implementado de ponta a ponta, inclusive o histórico de chamadas do celular (J08), e conferido com o motor simulado e com testes do
vídeo no Windows.

Fica para a Fase 15, com os números de teste e o usuário presente (ADR 0009):

- chamadas reais em grupo e por link;
- a captura da tela, que lê a tela do computador e por isso existe só como teste manual (`#[ignore]`).

## O que funciona

- **Vídeo em grupo (J04).**
  - **Ligar com vídeo.** Novo botão de câmera no topo de grupos, ao lado do telefone.
  - **Atender com vídeo.** Uma chamada de vídeo em grupo recebida agora pode ser atendida com vídeo.
  - **Câmera.** Liga e desliga em grupo como em 1:1.
  - **Grade.** Cada participante com a câmera ligada aparece num quadro com o nome, em 1, 2 ou 3 colunas, até
    8 vídeos. A própria imagem fica no canto.
  - **Decodificação.** O vídeo recebido chega marcado com quem mandou, e cada pessoa tem o seu decodificador.
  - **Perda de pacotes.** Se qualquer vídeo perde a sequência, o app pede um quadro-chave.
- **Compartilhar a tela (J06), em grupo e por link.**
  - **Ligar.** O botão de tela troca o que se envia: a câmera dá lugar à tela principal, em 1280×720. A troca é no
    mesmo canal, sem renegociar a chamada, e o primeiro quadro da tela já vem como quadro-chave.
  - **Parar.** A câmera volta (se estava ligada) ou o vídeo para.
  - **Quem compartilha.** Na lista aparece o ícone de tela; na grade, a tela de quem compartilha aparece inteira, sem
    corte.
- **Reações e mão levantada (J10), em grupo.**
  - **Reações.** O botão de reagir abre seis emojis. A reação de cada participante aparece por 4 s ao lado do nome.
  - **Mão levantada.** ✋ levanta e abaixa a própria mão e mostra a de quem levantou.
  - **Só em grupo.** Em 1:1 os botões não aparecem, e o motor recusa.
- **Chamar mais alguém (J11).**
  - **Adicionar.** Numa chamada em grupo, "Adicionar pessoa" abre a lista de contatos e chama quem for escolhido.
  - **Tocar de novo.** Quem foi chamado e não entrou ganha "Tocar de novo".
  - **Sem equivalente na biblioteca (J12).** Não há encerrar para todos nem remover participante. O app não mostra
    esses botões.
- **Links de chamada (J07).**
  - **Criar.** Na aba Chamadas: "Criar de voz" ou "Criar de vídeo", com "Copiar" e "Entrar".
  - **Entrar por um link colado.** Mostra antes a prévia: quem criou e se há aprovação para entrar.
    - Com aprovação, a janela fica em "Aguardando aprovação…" até quem administra aceitar.
    - Recusado, a janela some com o erro.
  - **Administrar a chamada.**
    - A janela lista quem pede para entrar, com Aprovar e Recusar, e tem a opção "Aprovar quem entra pelo link".
    - O link fica na janela com "Copiar link".
  - **Endereço validado.** O núcleo só aceita `https://call.whatsapp.com/<audio|video>/<token>` (ou o token), com
    token de até 64 letras, números, `-` e `_`. Outros endereços são recusados antes de ir à rede (teste).
- **Histórico (J08).**
  - **Do celular.** As chamadas feitas e recebidas no celular entram no histórico, sincronizadas pelo app-state
    (`CallLogSync`) e pelo histórico da vinculação (`CallLogHistory`).
  - **Leitura.** O resultado (atendida, perdida, recusada, sem resposta, falhou), a duração e o vídeo vêm do registro
    do celular. A direção vem de quem criou a chamada, como a biblioteca recomenda.
  - **Ignoradas:** chamadas agendadas, em andamento ou inválidas.
  - **Ligar de novo.** Chamadas de grupo ganham o botão de ligar de novo para o grupo.

## Por dentro

- **`ponte-video`.**
  - **Fonte trocável.** Uma fonte de vídeo é a câmera ou a tela, e o envio troca de fonte mantendo o canal da
    biblioteca. Se a nova fonte não abre, a antiga continua.
  - **Tela.** Captura pelo GDI, com redução HALFTONE, e conversão BGRA → NV12 (BT.601). O codificador é o mesmo:
    1,5 Mbps, quadro-chave a cada 2 s e 15 qps, o relógio que a biblioteca usa.
  - **Sem dependências novas:** só mais duas áreas do crate `windows`, que já estava no projeto.
- **Motor.**
  - **Vídeo marcado.** As unidades H.264 recebidas chegam com quem mandou, já pelo número (`VideoUnit`).
  - **Eventos novos:**
    - `CallReaction`, de `Reaction`;
    - `CallHand`, de `HandRaised`;
    - `CallScreenShare`, de `ScreenShareChanged`;
    - `CallWaitingRoom`, de `WaitingRoomUpdated`.
  - **Comandos novos:**
    - `call_reaction` e `raise_hand`;
    - `share_screen`;
    - `create_call_link`, `preview_call_link` e `join_call_link`;
    - `answer_waiting` e `set_call_approval`.
  - **Vídeo em grupo:** `group_call_by_id(...).video(...)` ao ligar.
- **Motor simulado** (dados fictícios, só nele):
  - o vídeo devolvido sai em nome do primeiro participante;
  - reações recebem a mesma reação de volta, e um participante acompanha a mão;
  - um link próprio é administrado, e um contato fictício pede para entrar;
  - um link de outra pessoa entra depois de 1 s.
- **App.**
  - **Vídeos recebidos.** São servidos em `media://video/f/<n>`, sem o número de ninguém no endereço.
  - **Entrada por link.** O id da chamada só existe no fim da entrada; a primeira notícia da chamada adota o id
    (teste).

## Testes desta etapa

- **Rust:**
  - `ponte-video`: conversão BGRA → NV12 com quatro cores (volta fiel em ±6) e largura ímpar; captura da tela (manual);
  - domínio:
    - endereços de link de chamada (válidos, outro domínio, mídia errada, token vazio, longo ou com `/`);
    - registro do histórico do celular → histórico (cada resultado, segundos ou milissegundos, duração negativa,
      registros ignorados);
  - motor simulado: `group_extras_and_call_links`. Cobre reação e mão recusadas em 1:1, vídeo em grupo, reação, mão,
    tela, chamar mais alguém e tocar de novo, link próprio com aprovação, link de vídeo que exige câmera e link de
    outra pessoa;
  - app: adoção do id ao entrar por link.
- **Interface (vitest):** tempo de vida das reações, nome nos vídeos, chamada em grupo ou por link e "Aguardando
  aprovação…".
- **Pipeline completo:** formatação, vitest, clippy `-D warnings`, workspace, proptest de 10 mil casos, release e smoke.

## Pendências

- **J04.** O indicador de quem fala; o teste com 8 pessoas fica para a Fase 15.
- **J06.**
  - Escolher uma janela ou outro monitor (hoje é a tela principal).
  - 1:1, que a biblioteca não documenta.
- **J07.** Cancelar enquanto espera aprovação: a biblioteca só devolve a chamada depois de admitida.
- **J08.** A validação com o celular real fica para a Fase 15.
- **J09.** Transferir a chamada entre aparelhos.
