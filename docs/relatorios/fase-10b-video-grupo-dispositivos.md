# Fase 10b — Vídeo 1:1, voz em grupo e dispositivos: relatório

**Data:** 25/11/2026 · **Situação:** vídeo 1:1, voz em grupo e escolha de dispositivos implementados de ponta a ponta.
Foram conferidos com o motor simulado e com testes do vídeo no Windows (codificador e decodificador reais).

Duas coisas ficam para a Fase 15 (ADR 0009), com os dois números de teste e o usuário presente:

- **Chamadas com números reais:** interoperabilidade com o app oficial e o MLow em grupo.
- **A câmera e o microfone de verdade.** O teste da câmera existe, mas fica marcado como manual (`#[ignore]`), porque
  liga a câmera do computador.

## O que funciona

- **Vídeo 1:1 (J03).**
  - **Ligar com vídeo.** Novo botão de câmera no topo da conversa 1:1, ao lado do telefone.
  - **Atender.** Uma chamada de vídeo recebida oferece "Atender com vídeo" e "Atender só com áudio", na janela e no aviso
    do Windows.
  - **Na chamada:**
    - o vídeo do outro lado ocupa a janela, que cresce para 560 px;
    - a própria câmera aparece no canto, espelhada;
    - o botão de câmera liga e desliga o envio a qualquer momento.
  - **Pedido de vídeo.** Numa chamada de voz, se o outro lado pede vídeo, aparece "Fulano quer ligar o vídeo" com
    "Ligar câmera", que aceita o pedido.
  - **Sem câmera do outro lado.** A janela mostra o avatar e "está sem câmera".
  - **Perda de pacotes.** Se o decodificador perde a sequência, o app pede um quadro-chave ao outro lado (no máximo a
    cada 500 ms). Se o outro lado pede um, a câmera manda o próximo quadro como quadro-chave.
- **Voz em grupo (J04).**
  - **Ligar.** Em grupos de que se é participante, o botão de telefone no topo liga para o grupo.
  - **Atender.** Uma chamada de grupo recebida aparece como "Grupo (quem ligou)" e agora pode ser atendida aqui,
    pela janela e pelo aviso do Windows.
  - **Participantes.** A lista de quem está na chamada aparece na janela, com o nome ("na chamada", "tocando" ou
    "saiu") e atualizada pelos eventos da biblioteca. Os números de LID são resolvidos para o telefone.
  - **Vídeo em grupo, ainda não.** A chamada de vídeo em grupo é atendida só com áudio, e o botão de câmera fica
    desligado em grupo.
- **Dispositivos (J05).**
  - **Escolha.** Em Configurações → Chamadas, escolhe-se o microfone, o alto-falante e a câmera; o padrão é "Padrão do
    Windows" (ou "Primeira disponível" para a câmera).
  - **Quando vale.** A escolha vale a partir da próxima chamada, ou da próxima vez que a câmera é ligada.
  - **Dispositivo desconectado.** Aparece como "Desconectado (usa o padrão)" e cai no padrão sem erro.
  - **Onde fica.** No arquivo `call-devices.json`, fora do banco da conta, como a aparência. Contém só os
    identificadores do Windows dos dispositivos.

## Vídeo (novo crate `ponte-video`, sem dependências novas)

Tudo pelas APIs do Windows (Media Foundation e WIC), pelo crate `windows` que o projeto já usava.

- **Câmera.** `IMFSourceReader` com o processamento de vídeo do Windows, em NV12, 640×480 e 15 qps.
- **Codificação.**
  - **Codificador:** H.264 Constrained Baseline do Windows (com recuo para Baseline), nível 3.1.
  - **Ajustes:** baixa latência, sem quadros B, taxa constante de 800 kbps e quadro-chave a cada 3 s ou quando
    pedido.
  - **Formato:** sai em Annex-B. Um quadro-chave sem SPS/PPS recebe os parâmetros guardados na frente.
- **Decodificação.**
  - **Decodificador:** o H.264 do Windows, em modo de baixa latência (`MF_LOW_LATENCY`). Sem ele, o decodificador
    segura quadros.
  - **Mudanças de resolução:** seguidas pelo `STREAM_CHANGE`, usando a abertura de exibição.
- **Na tela.**
  - **Conversão:** NV12 → BGR → JPEG (WIC).
  - **Entrega:** só o quadro mais recente, no protocolo `media://` (`video/remote` e `video/local`), sem cache. Nada
    vai para disco.
  - **Interface:** busca o quadro novo a cada ~66 ms.
- **Testes.**
  - **Ida e volta:** quadros sintéticos são codificados e decodificados com o codificador real do Windows. A estrutura
    (SPS, PPS, IDR) e a imagem ficam fiéis (PSNR de luminância > 28 dB).
  - **Visor:** transforma H.264 em JPEG.
  - **Annex-B:** separação e reparo de quadros-chave.
  - **Câmera:** teste manual.

## Motor

- **Biblioteca.**
  - **Ligar e atender com vídeo:** `video(fonte, destino)`.
  - **Câmera durante a chamada:** `start_video`/`stop_video`, e `accept_video` para o pedido do outro lado.
  - **Quadros-chave:** pedido com `request_peer_keyframe`.
  - **Grupo:** `group_call_by_id` para ligar. Ao atender, a oferta de grupo usa `audio()` (MLow, o único codec de
    grupo da biblioteca); a 1:1 continua em Opus (ADR 0006).
- **Eventos novos.**
  - `CallVideo`: o vídeo do outro lado ligou ou desligou, ou um pedido de vídeo.
  - `CallParticipants`: quem está na chamada em grupo.
  - `IncomingCall`: agora traz o grupo, não só "é grupo".
- **Motor simulado.**
  - **Vídeo:** devolve os quadros da câmera como se fossem do outro lado, o que permite ver a janela de vídeo de ponta
    a ponta.
  - **Grupo:** a chamada entra direto, com até três participantes fictícios. Os dados fictícios ficam só no motor
    simulado, marcado como tal.
  - **Teste novo:** vídeo ligado e desligado no meio da chamada, quadros que voltam, pedido de quadro-chave, chamada em
    grupo só para grupos e a lista de participantes.

## Testes desta etapa

- **Rust:**
  - `ponte-video`: 5 testes (4 automáticos e 1 manual);
  - `ponte-audio`: listagem de dispositivos (ids únicos) e busca de escolha inexistente;
  - motor simulado: `video_and_group_calls`;
  - app: preferência de dispositivos (salva, carrega e tolera arquivo corrompido).
- **Interface (vitest):** textos da chamada em grupo recebida e do estado dos participantes.
- **Pipeline completo:** formatação, vitest, clippy `-D warnings`, testes do workspace, proptest de convergência com
  10 mil casos, build de release e smoke.

## Pendências

- **J03.** A meta da matriz é 720p a 30 qps. Hoje é 640×480 a 15 qps, o padrão da biblioteca; subir depende da medição
  de CPU na Fase 15.
- **J04.**
  - **Vídeo em grupo:** a grade de vídeo e o indicador de quem fala.
  - **Estabilidade:** o teste com 8 participantes, na Fase 15.
- **J05.** Trocar o dispositivo **durante** a chamada sem derrubá-la. Hoje a troca vale para a próxima chamada.
- **Fase 10c:** compartilhar tela (J06), links de chamada e sala de espera (J07), sincronizar o histórico do celular
  (J08) e reações e levantar a mão (J10).
