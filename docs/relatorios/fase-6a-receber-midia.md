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

## Etapa 6b — Enviar mídia (25/11/2026)

- **Escolha dos arquivos.** Botão de anexar (seletor nativo do Windows, vários de uma vez) ou arrastar e soltar do
  Explorador na conversa. A prévia antes de enviar mostra imagem, vídeo, áudio ou documento, com legenda (enviada na
  primeira mídia) e resposta opcional.
- **Preparo.** O arquivo escolhido é copiado para a pasta de mídia já cifrado, em fluxo (memória constante). A
  interface gera a miniatura (96 px, JPEG), as dimensões e a duração a partir dessa cópia, pelo `media://`.
- **Fila de saída.** A mensagem fica pendente com a mídia e entra na mesma fila do texto. Na fila, a mídia é cifrada
  pelo WhatsApp em fluxo para um temporário e enviada em partes (`upload_stream`), com memória constante mesmo para 2 GB.
  O resultado do upload é guardado, então um reenvio (ACK perdido, queda) manda a mesma mídia sem subir de novo.
- **Tipos.** JPEG, PNG e WebP saem como imagem; MP4 como vídeo; MP3, OGG e M4A como áudio; o resto como documento,
  até 2 GB. Vídeos em outros formatos (MOV, MKV…) vão como documento até existir a transcodificação para H.264/AAC.
- **Teste:** envio de mídia de ponta a ponta no motor simulado (sobe uma vez, guarda o resultado, envia e fica como
  enviada, com a legenda).

**Pendente na Fase 6:**

- marcar mensagem de voz como reproduzida, velocidade 1,5×/2×, pausar e ouvir antes de enviar;
- pedir de novo ao celular mídia expirada no servidor (D16);
- transcodificação de vídeo;
- álbuns;
- medir a memória enviando um arquivo de 2 GB real (o caminho é em fluxo, mas a medição em conta real fica para a
  Fase 15).

## Etapa 6c — Fotos de perfil e proteção da conta (25/11/2026)

- **Fotos de perfil (E03).** A miniatura é buscada só quando o avatar aparece na tela e baixada apenas do CDN do
  WhatsApp, por https.
  - Fica guardada cifrada, como as mídias, e vale por 24 h ("sem foto" também fica guardado).
  - Quando o WhatsApp avisa que a foto mudou, a antiga vai para a lixeira.
- **Proteção contra restrição da conta (ADR 0011):**
  - limites de ritmo no núcleo: verificação de número (10/min e 60/dia), fotos de perfil (30/min) e conversas novas
    (20/h);
  - presença "online" só com a janela em uso, como o WhatsApp Web;
  - aviso de risco na primeira abertura, com "Entendi, continuar";
  - rotina de atualização da biblioteca e guia para os testes com números reais.- **Fumaça:**
  - 6c sem as proteções: 1,15 s e 82 MB.
  - Com as proteções: 1,7–2,5 s e 82–108 MB, medidos com um jogo aberto disputando CPU e GPU (a bateria inteira
    também levou o dobro do tempo).
  - A memória ficou igual; a medição da 1ª pintura será repetida com a máquina livre.

## Etapa 6d — Mensagem de voz (25/11/2026)

- **Captura e envio.** Botão de microfone no lugar de "enviar" quando o campo está vazio. A interface captura o
  microfone (48 kHz, mono, com cancelamento de eco e ruído) e envia o áudio ao núcleo em pedaços de 100 ms, em ordem.
- **Codificação no núcleo.** O núcleo codifica em **Opus** (libopus, perfil de voz, 32 kbps) e monta o **Ogg**, com
  os cabeçalhos `OpusHead` e `OpusTags` e as posições de amostra corretas (atraso do codificador mais amostras reais).
  Calcula a forma de onda (64 valores) durante a gravação e grava tudo já cifrado.
- **Na tela:** cronômetro, nível do microfone, "descartar" e "enviar". Mensagens com menos de 1 s são descartadas.
  O limite é de 30 minutos. Sair da conversa no meio descarta a gravação.
- **Bibliotecas novas** (autorizadas): `opus` (MIT/Apache, com a libopus BSD-3 compilada junto) e `ogg` (BSD-3).
  O CMake 4 exigiu `CMAKE_POLICY_VERSION_MINIMUM=3.5`, em `.cargo/config.toml`.
- **Teste:** grava 2 s de áudio, relê (decifrando), confere `OpusHead`/`OpusTags`, decodifica cada pacote com a
  libopus e confere a posição final exata.
- Na primeira gravação, o WebView pede permissão para usar o microfone.

## Etapa 6e — Encaminhar, colar imagem e velocidade (25/11/2026)

- **Encaminhar (C05).** Pelo menu da mensagem, para até 5 conversas (limite do app oficial, conferido também no
  núcleo, ADR 0011).
  - A cópia sai pela fila de saída com o rótulo "Encaminhada" e o texto atual (com edição).
  - A mídia reaproveita o arquivo que já está no servidor, sem novo upload.
  - Mensagens recebidas como encaminhadas também mostram o rótulo.
  - Apagadas e mídia ainda não enviada não podem ser encaminhadas.
- **Colar imagem (C27).** Ctrl+V de uma imagem no campo de mensagem abre a prévia de envio (até 16 MB).
- **Velocidade de áudio (D07).** 1×, 1,5× e 2× nos áudios e mensagens de voz.

