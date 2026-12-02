# Notas de versão

Cada seção vira as notas da versão publicada e o texto que o atualizador mostra (`tools/release.ps1`). Depois de
`<!-- en -->`, a mesma seção em inglês, mostrada com a interface em inglês.

## 0.1.4

Avisos de atualização mais visíveis.

- A faixa de versão nova ficou maior, na cor do tema, com o resumo da versão e o botão **Atualizar e reiniciar** em
  destaque. **O que mudou** mostra as novidades antes de atualizar, e o download mostra o andamento na própria faixa.
- O aviso não se perde mais quando o Ponte abre travado (bloqueio do app): a faixa aparece ao destravar.

<!-- en -->

More visible update notices.

- The new-version banner is bigger, in the theme color, with the release summary and a prominent **Update and
  restart** button. **What changed** shows the release notes before you update, and the download shows its progress
  right in the banner.
- The notice is no longer lost when Ponte opens locked (app lock): the banner shows up once you unlock.

## 0.1.3

Mencionar todos do grupo e uma aba Contatos mais limpa.

- Ao digitar "@" num grupo, a primeira sugestão é **Todos**: a mensagem chega como menção a todos do grupo, como no
  app oficial. Também funciona na legenda de fotos e vídeos.
- Mensagens recebidas com menção a todos aparecem com "@todos" em destaque e avisam mesmo com o grupo silenciado.
- A aba Contatos mostra só quem está salvo na agenda do celular, como no app oficial. Antes entravam também milhares de
  pessoas que só têm nome de perfil (gente dos grupos e do histórico). Na busca, quem não está salvo mas já conversou
  com você continua aparecendo.

<!-- en -->

Mention everyone in a group, and a cleaner Contacts tab.

- When you type "@" in a group, the first suggestion is **Everyone**: the message arrives as a mention of the whole
  group, like in the official app. It also works in photo and video captions.
- Received messages that mention everyone show "@everyone" highlighted and notify you even when the group is muted.
- The Contacts tab lists only people saved in your phone's address book, like the official app. Before, thousands of
  people with only a profile name (from groups and history) showed up too. Search still finds people you have chatted
  with who are not saved.

## 0.1.2

Avisos de atualização mais confiáveis.

- O Ponte procura versões novas toda vez que abre e a cada 6 horas enquanto fica aberto. Antes procurava no máximo
  uma vez por dia e só ao abrir, e uma busca que falhava contava como feita.
- Uma versão nova aparece na faixa uma vez; "Depois" esconde aquela versão até sair outra.
- Quando o arquivo de versões vem num formato inesperado, a mensagem diz isso em vez de "sem conexão".

<!-- en -->

More reliable update notices.

- Ponte checks for new versions every time it opens and every 6 hours while it stays open. Before, it checked at most
  once a day and only when opened, and a failed check counted as done.
- A new version shows up in the banner once; "Later" hides that version until another one comes out.
- When the release file comes in an unexpected format, the message says so instead of "no connection".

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
