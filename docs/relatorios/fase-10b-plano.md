# Fase 10b — Vídeo 1:1, voz em grupo e dispositivos: plano

**Data:** 25/11/2026.

## Vídeo 1:1 (J03): novo crate `ponte-video` (Media Foundation, sem dependências novas)

- **Câmera.** `IMFSourceReader` com o processamento de vídeo do Windows, que entrega quadros NV12 a 640×480 e 15 qps.
- **Codificação.** H.264 Constrained Baseline pelo codificador do Windows (`CLSID_MSH264EncoderMFT`): baixa latência,
  taxa constante de ~800 kbps, um quadro-chave a cada 3 s e quadro-chave quando pedido (`VideoKeyframeNeeded`). As
  unidades saem em Annex-B, com SPS/PPS no quadro-chave.
- **Decodificação.** Pelo decodificador do Windows (`CLSID_MSH264DecoderMFT`), de H.264 para NV12, seguindo as mudanças
  de formato do fluxo.
- **Na tela.** NV12 → BGR → JPEG (WIC), com o quadro mais recente servido pelo protocolo `media://`
  (`video/remote`, `video/local`). A interface busca o quadro novo a cada ~66 ms. Nada vai para disco.
- **Biblioteca.** `video(fonte, destino)` ao ligar e ao atender chamada de vídeo; `start_video`/`stop_video` para
  ligar e desligar a câmera durante a chamada.
- **Testes.**
  - Codificar quadros sintéticos e decodificar de volta: a estrutura H.264 (SPS, PPS, IDR) e a imagem ficam fiéis
    (PSNR).
  - JPEG.
  - A câmera, num teste manual (precisa da câmera do usuário).

## Voz em grupo (J04)

- **Atender.** Oferta de grupo com `accept(...)`.
- **Ligar.** Pelo grupo, com `voip().call(...).group(jid)`.
- **Interface.** Participantes na janela de chamada (eventos `GroupUpdated`).
- **Codec.** A biblioteca só faz grupo com MLow, e o risco do MLow no Windows (ADR 0006) fica registrado para a
  Fase 15.

## Dispositivos (J05)

- Listar microfones, alto-falantes e câmeras e escolher qual usar (vale para a próxima chamada).
