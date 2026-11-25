# Fase 6a — Receber mídia: relatório parcial

**Data:** 25/11/2026 · **Situação:** etapa 6a (receber e ver) implementada e testada sem conta real. O envio de mídia,
a gravação de voz e o critério de 2 GB sem +50 MB de RAM no envio ficam para a etapa 6b.

## Cobertura

| ID | Implementação |
|---|---|
| D01 Imagens | Miniatura borrada (que vem dentro da mensagem) até carregar; download automático só quando a imagem aparece na tela e tem até 8 MB; acima disso, "Baixar"; tela cheia com "Salvar" |
| D03 Vídeos | Miniatura e duração; ao tocar, baixa e reproduz com busca: o player lê trechos de até 4 MB, sem carregar o arquivo inteiro na memória |
| D05 Documentos | Cartão com tipo, nome e tamanho; "Salvar" grava uma cópia decifrada em Downloads e mostra no Explorador |
| D07 Voz e áudio | Forma de onda da mensagem e duração; ao tocar, baixa e reproduz |
| D10 Figurinhas | Estáticas e animadas (WebP), sem moldura |
| C16 Visualização única | A mídia de visualização única não é guardada |

## Como funciona

- **Descrição no banco, arquivo cifrado no disco.** A descrição da mídia, com a chave da mídia, fica no banco cifrado,
  num fato próprio (`SyncFact::Media`). O arquivo é baixado sob demanda direto para um arquivo cifrado:
  - AES-256-CTR (RustCrypto), com chave por arquivo derivada da chave mestra (HKDF);
  - a mídia nunca fica aberta no disco;
  - a biblioteca confere o SHA-256 do conteúdo no download.
- **Protocolo `media://`.** O WebView lê o arquivo por `http://media.localhost/<id>`.
  - O núcleo decifra só o trecho pedido (Range).
  - Aceita apenas nomes gerados pelo app, o que impede caminhos vindos de fora.
  - A CSP libera só essa origem para imagens e mídia.
- **Apagar remove do disco.** Apagar para todos, apagar para mim e limpar ou apagar a conversa mandam o arquivo para
  uma lixeira, que o app esvazia em seguida. A desvinculação apaga a pasta de mídia inteira.

## Testes

- Arquivo cifrado:
  - ida e volta com gravação fora de ordem, truncamento e leitura parcial;
  - o conteúdo não aparece aberto no disco;
  - outra chave não decifra;
  - arquivos estranhos são recusados.
- Protocolo:
  - faixas (inclusive sufixo e o limite de 4 MB num arquivo de 2 GB);
  - nomes de arquivo válidos;
  - exportação para Downloads com nome livre de conflito.
- Banco:
  - mídia aparece com miniatura e tamanho;
  - download registrado;
  - apagar, limpar e download que termina depois de apagada vão para a lixeira.
- Interface: tamanhos legíveis e durações.

## Limitações

- O motor simulado não tem arquivos de mídia: ao pedir, mostra um erro claro. A validação real fica para a Fase 15.
- Mídia expirada no servidor (pedir de novo ao celular, D16), regras de download automático por tipo e limite de
  cache ficam para a 6b.
- Fotos de perfil (E03) ficam para a 6b.
