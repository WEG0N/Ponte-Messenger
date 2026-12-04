# Modelo de recorte de pessoa (desfoque de fundo da câmera)

- Arquivo: `selfie_segmentation.onnx` (462 352 bytes)
- SHA-256: `3241ac4ad8aa35bdaf33946776db29f7c283a413aa0b0dacb9483594b4531aad`
- Origem: <https://huggingface.co/onnx-community/mediapipe_selfie_segmentation>, arquivo `onnx/model.onnx`, commit
  `be49485c8e027524be38591817fc5cd31bd9d00e`
- O que é: conversão para ONNX (opset 14) do modelo de recorte de selfie do MediaPipe, do Google
- Licença: Apache-2.0 (ver `NOTICE`)
- Entrada `pixel_values` [1, 3, 256, 256] RGB em 0..1; saída `alphas` [1, 1, 256, 256], chance de cada ponto ser a
  pessoa

Roda só no computador, pela biblioteca tract (Rust puro). Nada é enviado a lugar nenhum.
