# Notas de versão

Cada seção vira as notas da versão publicada e o texto que o atualizador mostra (`tools/release.ps1`). Depois de
`<!-- en -->`, a mesma seção em inglês, mostrada com a interface em inglês.

## 0.1.1

Correção para contas com muito histórico.

- Na primeira sincronização de uma conta grande, o banco deste computador ficava ocupado por vários segundos de cada
  vez: aparecia "erro no pool de conexões: timed out waiting for connection" e partes do histórico demoravam a entrar.
  Agora o histórico é gravado em pedaços menores, sem travar o resto do app.

<!-- en -->

Fix for accounts with a lot of history.

- During the first sync of a large account, the database on this computer stayed busy for several seconds at a time:
  "erro no pool de conexões: timed out waiting for connection" showed up and parts of the history took a while to
  arrive. History is now written in smaller pieces, without blocking the rest of the app.

## 0.1.0

Primeira versão do Ponte Messenger, cliente independente para Windows (não é um produto oficial do WhatsApp nem da
Meta).

- **Conversas:** vinculação por QR ou código, conversas e contatos sincronizados, mensagens com respostas,
  encaminhamento, edição, apagar, reações, menções, enquetes, eventos, mensagens temporárias, fixar, favoritas,
  listas, conversas trancadas e busca.
- **Mídia:** fotos, vídeos, álbuns, GIFs, documentos, figurinhas (e um criador de figurinhas), mensagens de voz com
  transcrição feita no próprio computador, vídeo-mensagens circulares, editor de imagem antes de enviar, a câmera do
  PC e arrastar arquivos de e para o Explorador.
- **Grupos, comunidades, canais (seguir, criar e publicar) e status.**
- **Chamadas:** de voz e vídeo, 1:1 e em grupo, com compartilhar a tela, reações, mão levantada e links de chamada.
- **Privacidade:** controles da conta, contatos bloqueados, bloqueio do app com Windows Hello ou senha, e banco e mídia
  cifrados neste computador.
- **Avisos do Windows:** com resposta direta, mais a bandeja, iniciar com o Windows, atalhos de teclado e a interface em
  português e inglês.
- **Aparência:** paletas próprias em verde, tema claro e escuro e papel de parede com desenhos próprios.
- **Atualização automática:** as versões são assinadas, e nada é instalado sem você pedir.

O programa é distribuído nos termos da AGPL-3.0, e o código-fonte completo acompanha esta versão (veja o NOTICE).

<!-- en -->

First release of Ponte Messenger, an independent client for Windows (not an official WhatsApp or Meta product).

- **Chats:** linking by QR or code, synced chats and contacts, messages with replies, forwarding, editing,
  deleting, reactions, mentions, polls, events, disappearing messages, pinning, favorites, lists, locked chats and
  search.
- **Media:** photos, videos, albums, GIFs, documents, stickers (and a sticker maker), voice messages transcribed on
  this computer, round video messages, an image editor before sending, the PC camera and dragging files to and
  from File Explorer.
- **Groups, communities, channels (follow, create and post) and status.**
- **Calls:** voice and video, 1:1 and group, with screen sharing, reactions, raised hand and call links.
- **Privacy:** account controls, blocked contacts, app lock with Windows Hello or a password, and an encrypted database
  and media on this computer.
- **Windows notifications:** with direct reply, plus the tray, start with Windows, keyboard shortcuts and the
  interface in Portuguese and English.
- **Look:** our own green palettes, light and dark themes and a wallpaper with our own doodles.
- **Automatic updates:** releases are signed, and nothing is installed unless you ask.

The program is distributed under the AGPL-3.0, and the complete source code comes with this release (see NOTICE).
