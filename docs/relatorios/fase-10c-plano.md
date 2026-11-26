# Fase 10c — Em grupo: vídeo, tela, reações, mão levantada e links de chamada: plano

**Data:** 25/11/2026.

A biblioteca entrega tudo isto em chamadas de grupo. As reações, a mão levantada e a tela andam no canal de dados do
grupo; numa chamada 1:1 elas não existem, e o app não as oferece lá.

## Vídeo em grupo (J04)

- **Quadros.** Cada quadro de vídeo recebido vem com quem o mandou (`VideoFrame.sender`). O app mantém um
  decodificador por participante e serve cada um em `media://video/p/<n>`.
- **Tela.** Uma grade com quem está com a câmera ligada e, no canto, a própria câmera.
- **Câmera.** Passa a poder ser ligada em grupo: `video(...)` ao ligar e ao atender, e `start_video` no meio da chamada.

## Compartilhar tela (J06), em grupo

- **Captura.** Da tela principal pelo GDI (`BitBlt` em 1280×720 com `HALFTONE`), convertida para NV12. Usa o mesmo
  codificador H.264, a 5 qps. Sem dependências novas.
- **Biblioteca.** `start_screen_share`/`stop_screen_share` trocam o papel da fonte de vídeo (câmera ↔ tela). O app
  troca a fonte dos quadros no mesmo canal, sem renegociar.
- **Eventos.** `ScreenShareChanged` avisa quem está compartilhando, e a grade destaca essa pessoa.

## Reações e levantar a mão (J10)

- **Enviar.** Seis emojis com `send_reaction`. A reação aparece por 4 s sobre quem reagiu.
- **Mão levantada.** Com `set_hand_raised`, e o evento `HandRaised` mostra ✋ ao lado do participante.

## Links de chamada e sala de espera (J07)

- **Criar.** `create_call_link(áudio|vídeo)` cria o link `https://call.whatsapp.com/...`, com "Copiar".
- **Entrar por um link colado.**
  - **Prévia:** `preview_call_link` mostra quem criou e se há sala de espera.
  - **Entrar:** `call_link(...).audio(...).start()`.
- **Sala de espera.**
  - Quem administra a chamada vê os pedidos (`WaitingRoomUpdated`) e aprova ou recusa (`admit_waiting_user` /
    `deny_waiting_user`).
  - Pode ligar ou desligar a aprovação (`set_approval_required`).
  - Quem espera vê "Aguardando aprovação".

## Testes

- **Vídeo:** conversão BGRA → NV12 (com imagens sintéticas) e o visor por participante. A captura da tela fica num teste
  manual (`#[ignore]`): ela lê a tela do usuário, então só roda com ele presente.
- **Motor simulado:** reações, mão, tela e participantes com vídeo, link criado, entrada por link com sala de espera e
  aprovação.
- **Interface:** textos e o tempo de vida das reações (vitest).
- **Pipeline completo.**

## Fica para depois

- **Sincronizar o histórico do celular (J08):** depende de mensagens de histórico ainda não expostas pela biblioteca;
  será investigado.
- **Transferir chamada entre dispositivos (J09).**
