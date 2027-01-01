# Notas de versão

Cada seção vira as notas da versão publicada e o texto que o atualizador mostra (`tools/release.ps1`). Depois de
`<!-- en -->`, a mesma seção em inglês, mostrada com a interface em inglês.

## 0.1.20

Vídeo sem atraso nas chamadas no Windows 11, e biblioteca do WhatsApp em dia.

- **Vídeo atrasado no Windows 11:** nas chamadas de vídeo, a sua imagem podia sair quase um segundo atrasada. O
  codificador do Windows segurava 12 quadros antes de mandar o primeiro, porque o modo de baixa latência era ligado
  tarde demais. Agora cada quadro sai na hora.
- **Biblioteca do WhatsApp em dia:** versão de 31 de dezembro, com 121 mudanças desde a 0.1.19. As leituras e
  confirmações não se perdem mais depois de muito tempo sem conexão, os reenvios em grupos acham os aparelhos certos, e
  votos em enquetes e respostas a eventos reconhecem melhor quem criou.
- **Por dentro:** componentes menores atualizados.

<!-- en -->

No more video delay in calls on Windows 11, and the WhatsApp library is up to date.

- **Delayed video on Windows 11:** in video calls, your picture could go out almost a second late. The Windows encoder
  held 12 frames before sending the first one, because low-latency mode was turned on too late. Now each frame goes
  out right away.
- **WhatsApp library up to date:** December 31 version, with 121 changes since 0.1.19. Read state and receipts are no
  longer lost after a long time offline, resends in groups find the right devices, and poll votes and event replies
  are better at recognizing who created them.
- **Under the hood:** smaller components updated.

## 0.1.19

Fim do "Conectando" que não saía, e sincronização mais leve ao abrir.

- **Preso em "Conectando":** ao abrir com muita coisa acumulada, o Ponte às vezes ficava em "Conectando" até ser
  reaberto, e as mensagens enviadas ficavam no relógio. Uma rajada de confirmações de leitura enchia uma fila interna,
  e o aviso de que a conexão estava pronta se perdia. Agora nenhum desses avisos é descartado, e o de conexão passa
  na frente.
- **Confirmações e histórico:** pela mesma causa, algumas confirmações de entrega e leitura podiam sumir, e partes do
  histórico só apareciam na abertura seguinte. Agora tudo é aplicado, em ordem.
- **Sincronização mais leve:** as confirmações são gravadas em lotes, a lista de conversas é relida menos vezes
  durante a rajada e as notificações não seguram mais o resto. Mensagens da mesma conversa que chegam juntas viram um
  aviso só.
- **Banco local:** corrigida uma falha rara de "banco ocupado" quando o Ponte renovava uma conexão no meio de uma
  gravação.
- **Biblioteca do WhatsApp em dia:** versão de 22 de dezembro, com 51 mudanças desde a 0.1.18. Mensagens reenviadas
  para os seus outros aparelhos chegam no formato certo, a sincronização da conta continua mesmo quando uma parte vem
  com defeito, e as chamadas conferem melhor os dados que recebem.

<!-- en -->

No more getting stuck on "Connecting", and lighter syncing on startup.

- **Stuck on "Connecting":** when opened with a lot queued up, Ponte sometimes stayed on "Connecting" until it was
  reopened, and sent messages stayed on the clock icon. A burst of read receipts filled an internal queue, and the
  notice that the connection was ready got lost. Now none of these notices are dropped, and the connection one goes
  first.
- **Receipts and history:** for the same reason, some delivery and read receipts could go missing, and parts of the
  history only showed up the next time Ponte was opened. Now everything is applied, in order.
- **Lighter syncing:** receipts are saved in batches, the chat list is reloaded fewer times during the burst, and
  notifications no longer hold up everything else. Messages from the same chat that arrive together become a single
  notification.
- **Local database:** fixed a rare "database busy" failure when Ponte renewed a connection in the middle of a write.
- **WhatsApp library up to date:** December 22 version, with 51 changes since 0.1.18. Messages resent to your other
  devices arrive in the right format, account syncing continues even when one part comes in damaged, and calls check
  the data they receive more carefully.

## 0.1.18

Vinculação por QR code e por número funcionando de novo.

- **QR code e código por número:** na 0.1.17, o Ponte levava cerca de meio minuto para conseguir abrir a conexão
  com o WhatsApp, e o QR demorava ou nem aparecia. Quando os QR acabavam sem ser lidos e a tela era aberta de novo,
  ela ficava parada em "Gerando o QR…" em vez de oferecer um novo, e o pedido de código por número não chegava ao
  WhatsApp. Agora a conexão abre na hora, a tela mostra "Gerar novo QR" quando os QR acabam, e o código por número
  reconecta sozinho antes de ser pedido.
- **Por dentro:** as ferramentas usadas para montar e testar a interface do Ponte foram atualizadas para as versões
  mais novas (Vite 8, Vitest 5 e TypeScript 7). Nada muda no uso; a interface é a mesma da 0.1.17.

<!-- en -->

Linking by QR code and by phone number works again.

- **QR code and phone number code:** in 0.1.17, Ponte took about half a minute to open the connection to WhatsApp,
  and the QR code was slow to appear or didn't appear at all. When the QR codes ran out unread and the screen was
  opened again, it stayed on "Generating the QR code…" instead of offering a new one, and the phone number code request
  didn't reach WhatsApp. Now the connection opens right away, the screen shows "Generate a new QR code" when the codes run
  out, and the phone number code reconnects on its own before being requested.
- **Under the hood:** the tools used to build and test Ponte's interface were updated to their newest versions
  (Vite 8, Vitest 5 and TypeScript 7). Nothing changes in use; the interface is the same as in 0.1.17.

## 0.1.17

Biblioteca do WhatsApp atualizada de novo, com envios a grupos e conexão mais firmes.

- **Biblioteca do WhatsApp em dia:** o Ponte passa a usar a versão de 16 de dezembro da biblioteca que fala com o
  WhatsApp, com 138 mudanças desde a 0.1.16.
- **Grupos:** um participante que o servidor recusa pelo número volta a receber pelo outro identificador dele, um
  aparelho com endereço errado não trava mais o envio para o resto do grupo, e a lista de participantes se recupera
  sozinha quando fica corrompida.
- **Conexão:** o Ponte não fica mais preso a uma conexão morta que parecia ativa, e quando o servidor pede para ir
  mais devagar ele reconecta em vez de insistir.
- **Fotos e arquivos:** quando o servidor de mídia pede para esperar, o Ponte espera em vez de tentar outros
  servidores em sequência.
- **Chamadas:** a qualidade se ajusta melhor à rede durante a chamada, e chamadas em grupo conectam por mais
  servidores.
- **Privacidade:** as confirmações de leitura seguem a sua configuração também em status e listas de transmissão, e
  uma mudança nessa configuração feita no celular vale no Ponte na hora.
- **Base do aplicativo:** Tauri 2.13.

<!-- en -->

WhatsApp library updated again, with steadier group sends and connection.

- **WhatsApp library up to date:** Ponte now uses the December 16 version of the library that talks to WhatsApp,
  with 138 changes since 0.1.16.
- **Groups:** a participant the server refuses by phone number is reached again through their other identifier, a
  wrongly addressed device no longer blocks the send to the rest of the group, and the participant list recovers on
  its own when it gets corrupted.
- **Connection:** Ponte no longer gets stuck on a dead connection that looked alive, and when the server asks it to
  slow down it reconnects instead of insisting.
- **Photos and files:** when the media server asks to wait, Ponte waits instead of trying other servers one after
  another.
- **Calls:** quality adapts better to the network during the call, and group calls connect through more servers.
- **Privacy:** read receipts follow your setting in status and broadcast lists too, and a change to that setting made
  on the phone applies in Ponte right away.
- **App foundation:** Tauri 2.13.

## 0.1.16

Biblioteca do WhatsApp atualizada, com correções em chamadas e na conexão.

- **Biblioteca do WhatsApp em dia:** o Ponte passa a usar a versão de 10 de dezembro da biblioteca que fala com o
  WhatsApp, com 73 mudanças desde a anterior. A correção dos envios a grupos da 0.1.15 agora vem dela.
- **Chamadas recebidas:** a chamada continua tocando no Ponte quando outro aparelho seu a recusa, e uma chamada que
  já acabou não toca mais ao reconectar.
- **Chamadas feitas:** quem recebe vê desde o início se o seu microfone está desligado.
- **Vídeo:** a orientação da imagem não pula mais entre quadros, e o vídeo em chamadas de grupo começa sem a troca de
  sinais das chamadas a dois.
- **Ao reconectar:** as mensagens que chegaram com o Ponte fechado são baixadas num ritmo que não sobrecarrega a
  conexão.

<!-- en -->

WhatsApp library updated, with fixes to calls and to the connection.

- **WhatsApp library up to date:** Ponte now uses the December 10 version of the library that talks to WhatsApp, with
  73 changes since the previous one. The group send fix from 0.1.15 now comes from it.
- **Incoming calls:** a call keeps ringing in Ponte when another of your devices declines it, and a call that already
  ended no longer rings on reconnect.
- **Outgoing calls:** the other person sees from the start whether your microphone is off.
- **Video:** the picture's orientation no longer jumps between frames, and video in group calls starts without the
  handshake one-to-one calls use.
- **On reconnect:** messages that arrived while Ponte was closed are downloaded at a pace that doesn't overload the
  connection.

## 0.1.15

Envios em grupo voltando a funcionar: fotos, reações e votos em enquete.

- **Fotos, reações e votos em grupos:** desde 7 de dezembro, alguns envios a grupos ficavam parados no relógio ou
  falhavam com "falha do motor: … code=400, text=bad-request". O servidor do WhatsApp passou a recusar um pedido de
  chaves que o Ponte fazia para participantes que ele ainda não conhecia, e um único participante recusado derrubava
  o envio para o grupo inteiro. Agora o Ponte usa o pedido que o WhatsApp Web usa nesse caso; quem ainda não tem
  aparelhos conhecidos recebe no celular principal, como no WhatsApp Web, e um participante que continuar recusado
  fica de fora sem impedir o resto do grupo de receber.

<!-- en -->

Group sends working again: photos, reactions and poll votes.

- **Photos, reactions and votes in groups:** since December 7, some sends to groups stayed on the clock or failed
  with "engine failure: … code=400, text=bad-request". WhatsApp's server started refusing a key request Ponte made
  for members it did not know yet, and a single refused member failed the send to the whole group. Ponte now uses
  the request WhatsApp Web uses in that case; members with no known devices get it on their main phone, as in
  WhatsApp Web, and a member who is still refused is left out without stopping the rest of the group from receiving
  it.

## 0.1.14

Campo de mensagem novo com o botão +, tradução no computador (inclusive antes de enviar), figurinhas com som, Pix e
datas com um clique, conversa em PDF, corte de vídeo e mais atalhos para o dia a dia.

- **Botão + no campo de mensagem:** como no app oficial, os anexos ficam num menu só (Documento, Fotos e vídeos,
  Câmera, Contato, Enquete, Evento, Localização, Nova figurinha e Agendar mensagem), com o botão de emojis e
  figurinhas logo ao lado.
- **Enviar localização:** pelo menu +, use a localização atual do Windows ou cole coordenadas ou um link de mapa,
  com nome e endereço opcionais. O Ponte não carrega mapa nenhum por conta própria; **Ver no mapa** abre o navegador
  só se você pedir.
- **Traduzir antes de enviar:** com a tradução ativada, o botão de tradução ao lado do enviar traduz o que você
  escreveu para a língua escolhida (lembrada por conversa) e mostra o resultado para conferir antes de usar.
- **Barra de formatação:** ao selecionar um trecho no campo, aparecem negrito, itálico, tachado, código,
  monoespaçado, listas e citação. Ctrl+B, Ctrl+I e Ctrl+Shift+X também funcionam.
- **Copiar Pix, boleto e afins:** mensagens com Pix copia e cola, chave Pix, linha digitável de boleto, CPF, CNPJ ou
  CEP ganham um botão para copiar já no formato que o app do banco aceita.
- **Data vira compromisso:** "amanhã às 15h", "12/12 às 9h30" ou "sexta às 10:00" numa mensagem ganham **Adicionar à
  agenda**, que abre o compromisso no calendário do Windows para você conferir e salvar.
- **Pular para as menções:** num grupo com mensagens novas que mencionam você (ou @todos), o botão **@** leva a cada
  uma delas.
- **Voltar onde parou:** quem sai de uma conversa no meio da leitura volta, na próxima vez, para o mesmo ponto.
- **Buscar o que foi dito:** as mensagens de voz transcritas entram na busca.
- **Vídeo em janela flutuante:** o botão no canto do vídeo abre uma janela pequena, sempre por cima, que continua de
  onde você parou.
- **Salvar como MP3:** no menu de uma mensagem de voz, salva o áudio em MP3 na pasta Downloads.
- **Exportar participantes:** no painel do grupo, **Exportar para planilha** salva nome, telefone e papel de cada
  participante num arquivo que abre no Excel.
- **Esconder o Ponte em capturas:** em Configurações > Conversas, escolha esconder as janelas do Ponte de prints,
  gravações e compartilhamentos de tela sempre ou só no modo apresentação (o padrão).
- **Modo bateria:** com o notebook fora da tomada, o Ponte não baixa vídeos e documentos sozinho e desliga as
  animações. Dá para desligar em Configurações > Conversas.

- **Traduzir mensagens:** em Configurações > Conversas > Tradução, ative para baixar o modelo de tradução (cerca de
  1,7 GB, uma vez). Depois, **Traduzir** no menu de uma mensagem mostra a tradução logo abaixo dela, para a língua do
  Ponte. Roda neste computador: o texto não sai daqui.
- **Figurinhas com som:** as figurinhas com áudio tocam ao clicar, com um selo de som no canto. Ao criar uma
  figurinha, dá para gravar um som de até 15 segundos.
- **Coleções de figurinhas:** o seletor separa as figurinhas pelas coleções a que pertencem e tem busca por emoji
  ou pelo nome da coleção. Nas que você cria, escolha até 3 emojis para achá-las depois.
- **Conversa em PDF:** no menu da conversa, **Salvar conversa em PDF** gera um arquivo com os balões, as datas e as
  fotos e figurinhas já baixadas, na pasta Downloads.
- **Cortar vídeo:** na prévia antes de enviar, **Cortar** escolhe o trecho do vídeo e tem a opção de tirar o som.
- **Várias conversas de uma vez:** Ctrl+clique ou Shift+clique marca conversas na lista para marcar como lidas,
  silenciar por 8 horas ou arquivar.
- **Barra lateral:** o número de conversas não lidas aparece em Conversas e um ponto aparece em Status quando há
  novidades. A sua foto, no pé da barra, abre o Perfil.
- **Mensagens de voz em sequência:** ao terminar uma mensagem de voz, a seguinte da mesma pessoa começa sozinha.
- **Qualidade da chamada:** três barrinhas ao lado do tempo da chamada mostram se a conexão está boa, instável ou
  ruim.
- **Janela sempre por cima:** a janela separada de uma conversa tem o botão **Sempre por cima**, lembrado por
  conversa.
- **Modo apresentação:** ao compartilhar a tela numa chamada, os avisos saem sem o texto das mensagens e o modo
  discreto liga. Para apresentar em outro programa, ligue pela bandeja ou com Ctrl+Shift+A.
- **Conectando depois de vincular:** logo depois de ler o QR code ou digitar o código, o Ponte ficava cerca de um
  minuto em "Sem conexão · Conectando ao WhatsApp…". A biblioteca do WhatsApp esperava um sinal que o servidor não
  manda numa vinculação nova. Agora espera só alguns segundos, e a faixa diz "Conectando" em vez de "Sem conexão".

<!-- en -->

A new message box with the + button, on-device translation (also before sending), stickers with sound, one-click Pix
and dates, chats as PDF, video trimming and more everyday shortcuts.

- **+ button in the message box:** as in the official app, attachments live in a single menu (Document, Photos and
  videos, Camera, Contact, Poll, Event, Location, New sticker and Schedule message), with the emoji and sticker button
  right next to it.
- **Send location:** from the + menu, use Windows' current location or paste coordinates or a map link, with an
  optional name and address. Ponte loads no map on its own; **View on map** opens the browser only if you ask.
- **Translate before sending:** with translation on, the translate button next to send translates what you wrote
  into the chosen language (remembered per chat) and shows the result for you to check before using it.
- **Formatting bar:** select part of the text to get bold, italic, strikethrough, code, monospace, lists and quote.
  Ctrl+B, Ctrl+I and Ctrl+Shift+X work too.
- **Copy Pix, bank slips and more:** messages with a Pix code, Pix key, bank slip number, CPF, CNPJ or CEP get a
  button to copy them in the format banking apps accept.
- **Dates become events:** "tomorrow at 3pm"-style dates in Portuguese ("amanhã às 15h", "12/12 às 9h30") get **Add to
  calendar**, which opens the event in the Windows calendar for you to check and save.
- **Jump to mentions:** in a group with new messages mentioning you (or @everyone), the **@** button takes you to each
  of them.
- **Back where you left off:** leave a chat mid-read and it reopens at the same spot next time.
- **Search what was said:** transcribed voice messages are now found by search.
- **Floating video window:** the button in the video's corner opens a small always-on-top window that continues where
  you stopped.
- **Save as MP3:** in a voice message's menu, saves the audio as MP3 in the Downloads folder.
- **Export members:** in the group panel, **Export to spreadsheet** saves each member's name, phone and role in a file
  that opens in Excel.
- **Hide Ponte from captures:** in Settings > Chats, choose to hide Ponte's windows from screenshots, recordings and
  screen sharing always or only in presentation mode (the default).
- **Battery mode:** with the laptop unplugged, Ponte doesn't download videos and documents on its own and turns off
  animations. You can turn it off in Settings > Chats.

- **Translate messages:** in Settings > Chats > Translation, turn it on to download the translation model (about
  1.7 GB, once). Then **Translate** in a message's menu shows the translation right below it, in Ponte's language.
  It runs on this computer: the text never leaves it.
- **Stickers with sound:** stickers with audio play when clicked, with a sound badge in the corner. When making a
  sticker, you can record a sound of up to 15 seconds.
- **Sticker packs:** the picker groups stickers by the pack they belong to and searches by emoji or pack name. On
  the ones you make, pick up to 3 emojis to find them later.
- **Chat as PDF:** in the chat menu, **Save chat as PDF** creates a file with the bubbles, dates and the photos and
  stickers already downloaded, in the Downloads folder.
- **Trim video:** in the preview before sending, **Trim** picks the part of the video to send, with an option to
  remove the sound.
- **Several chats at once:** Ctrl+click or Shift+click selects chats in the list to mark as read, mute for 8 hours
  or archive.
- **Sidebar:** the number of unread chats shows on Chats and a dot shows on Status when there is something new. Your
  photo, at the bottom of the bar, opens your Profile.
- **Voice messages in a row:** when a voice message ends, the next one from the same person starts on its own.
- **Call quality:** three small bars next to the call timer show whether the connection is good, unstable or poor.
- **Always on top:** a chat's separate window has an **Always on top** button, remembered per chat.
- **Presentation mode:** while you share your screen in a call, notifications hide the message text and discreet
  mode turns on. To present in another program, turn it on from the tray or with Ctrl+Shift+A.
- **Connecting after linking:** right after scanning the QR code or entering the code, Ponte sat for about a minute on
  "Offline · Connecting to WhatsApp…". The WhatsApp library waited for a signal the server does not send for a new
  link. It now waits only a few seconds, and the banner says "Connecting" instead of "Offline".

## 0.1.13

Som das chamadas corrigido, Configurações de cara nova e uma paleta com as cores clássicas.

- **Som nas chamadas:** nas chamadas com uma pessoa, nenhum dos lados se ouvia. O áudio do celular chegava, mas num
  formato que o Ponte recusava, porque o Ponte pedia um formato diferente do padrão do WhatsApp. Agora o Ponte usa o
  mesmo formato do celular e só troca de formato quando o outro lado pede.
- **Configurações de cara nova:** a tela começa com a sua foto, o recado e uma busca, seguidos da lista de seções
  (Geral, Perfil, Conta, Privacidade, Conversas, Vídeo e voz, Notificações, Armazenamento, Atalhos do teclado, Ajuda
  e sobre). Cada seção abre no lugar da lista, com o botão de voltar.
- **Paleta Clássico:** em Configurações > Conversas > Tema, uma paleta com as cores clássicas do app oficial, no
  tema claro e no escuro.
- **Barra lateral:** ícones maiores.
- **Segurança:** atualizada uma biblioteca de leitura de dados (serde_json) por dois avisos de segurança publicados
  nesta semana.

<!-- en -->

Call sound fixed, a fresh Settings screen and a palette with the classic colors.

- **Call sound:** in one-to-one calls, neither side could hear the other. The phone's audio arrived, but in a format
  Ponte rejected, because Ponte asked for a format other than WhatsApp's default. Ponte now uses the same format as
  the phone and only switches when the other side asks for it.
- **Fresh Settings:** the screen opens with your photo, your about and a search box, followed by the list of sections
  (General, Profile, Account, Privacy, Chats, Video and voice, Notifications, Storage, Keyboard shortcuts, Help and
  about). Each section opens in place of the list, with a back button.
- **Classic palette:** in Settings > Chats > Theme, a palette with the official app's classic colors, in light and
  dark.
- **Sidebar:** larger icons.
- **Security:** a data-parsing library (serde_json) was updated for two security advisories published this week.

## 0.1.12

Correções nas chamadas e várias melhorias de uso no dia a dia.

- **Vídeo em pé:** na chamada de vídeo, a imagem de quem liga pelo celular em pé aparecia deitada. Agora cada quadro
  é girado conforme o celular está sendo segurado, e a imagem recebida aparece inteira.
- **Som das chamadas:** em Configurações > Chamadas, os botões **Testar alto-falante** (toca um bipe) e **Testar
  microfone** (mostra o nível captado) conferem o som pelo mesmo caminho de uma chamada. Se o fone ou o alto-falante
  cair no meio da chamada, o Ponte reabre o som sozinho. O registro do app passa a anotar, sem nenhum conteúdo,
  quanto áudio foi enviado e recebido e os avisos da conexão de áudio, para achar a causa quando o som não sai.
- **Mensagens favoritas:** a estrela no topo da lista de conversas mostra todas as mensagens favoritadas; clicar abre
  a conversa já na mensagem. Os resultados da busca também levam direto à mensagem.
- **Não lidas:** ao abrir uma conversa, a divisória "N mensagens não lidas" marca onde você parou, com um botão para
  voltar a ela, e um botão leva às mensagens mais recentes.
- **Desfazer:** ao arquivar uma conversa, apagar mensagens para você ou sair de um grupo, um aviso com **Desfazer**
  fica alguns segundos no rodapé.
- **Tamanho do texto:** em Configurações > Aparência, aumente só a letra das mensagens, sem mexer no resto da
  interface.
- **Bandeja do Windows:** o menu do ícone mostra o estado da conexão e tem **Não perturbe por 1 hora** e **Marcar
  tudo como lido**.
- **Sem conexão:** a faixa diz há quanto tempo, o motivo provável (sem internet ou o WhatsApp não respondeu) e tem
  **Tentar agora**.
- **Texto grande colado:** colar um texto muito longo oferece mandar como arquivo .txt.
- **Prévia de documentos:** no painel de mídia, PDFs mostram a primeira página e imagens enviadas como documento
  abrem direto, sem sair do app.
- **Dicas:** na primeira abertura, alguns cartões com atalhos úteis; somem quando você fecha.

<!-- en -->

Call fixes and several everyday improvements.

- **Upright video:** in video calls, the picture of someone calling from a phone held upright showed sideways. Each
  frame is now rotated to match how the phone is held, and the received picture is shown in full.
- **Call sound:** in Settings > Calls, **Test speaker** (plays a beep) and **Test microphone** (shows the level
  picked up) check the sound through the same path as a call. If the headset or speaker drops during a call, Ponte
  reopens the sound on its own. The app log now records, with no content at all, how much audio was sent and
  received and the audio connection warnings, to find the cause when there is no sound.
- **Starred messages:** the star at the top of the chat list shows every starred message; clicking opens the chat
  right at the message. Search results also take you straight to the message.
- **Unread:** when you open a chat, the "N unread messages" divider marks where you left off, with a button to go
  back to it, and another button takes you to the latest messages.
- **Undo:** when you archive a chat, delete messages for yourself or leave a group, a notice with **Undo** stays at
  the bottom for a few seconds.
- **Text size:** in Settings > Appearance, make only the message text bigger, without changing the rest of the
  interface.
- **Windows tray:** the icon menu shows the connection status and has **Do not disturb for 1 hour** and **Mark all
  as read**.
- **Offline:** the banner says for how long, the likely reason (no internet or WhatsApp did not respond) and has
  **Try now**.
- **Large pasted text:** pasting a very long text offers to send it as a .txt file.
- **Document preview:** in the media panel, PDFs show their first page and images sent as documents open right away,
  without leaving the app.
- **Tips:** on first launch, a few cards with useful shortcuts; they go away when you close them.

## 0.1.11

Mensagens de voz mais completas, busca dentro da conversa, fotos em HD e mais.

- **Mensagem de voz:** pause e retome a gravação e ouça antes de enviar. O áudio continua tocando quando você troca
  de conversa, com a barra "Tocando agora" no topo da lista para pausar, mudar a velocidade ou voltar à conversa. Ao
  ouvir uma mensagem de voz recebida, quem mandou vê que ela foi reproduzida, como no celular.
- **Busca na conversa:** a lupa no topo da conversa procura só nela, com anterior e próximo (Enter e Shift+Enter) e a
  lista de resultados. O calendário ao lado pula direto para um dia.
- **Fotos em HD:** na prévia de envio, escolha **Padrão** (até 1600 px, leve) ou **HD** (até 4096 px). Antes as fotos
  iam sempre no tamanho original, às vezes com dezenas de MB. A escolha fica guardada.
- **"Encaminhada com frequência"** aparece nas mensagens encaminhadas 5 vezes ou mais, e ao encaminhar de novo a
  contagem vai junto, como no app oficial.
- **Figurinha com fundo recortado:** em Criar figurinha, marque "Recortar o fundo" para deixar só a pessoa da foto. O
  recorte é feito no computador, com o mesmo modelo do desfoque de fundo das chamadas.
- **Respostas prontas em qualquer conta:** em conta comum, crie textos em Configurações e use digitando `/` no começo
  da mensagem. Ficam só neste computador. Na conta Business continuam as respostas rápidas do celular.
- **Não perturbe com horário:** em Configurações > Notificações, silencie todo dia num horário (por exemplo, das 22h
  às 7h). No painel de uma conversa, "Avisar mesmo no Não perturbe" faz ela avisar sempre.

<!-- en -->

More complete voice messages, search inside a chat, HD photos and more.

- **Voice messages:** pause and resume the recording and listen before sending. Audio keeps playing when you switch
  chats, with a "Now playing" bar above the chat list to pause, change the speed or go back to the chat. When you
  listen to a voice message you received, the sender sees it was played, as on the phone.
- **Search in a chat:** the magnifier at the top of the chat searches only that chat, with previous and next (Enter
  and Shift+Enter) and a list of results. The calendar next to it jumps straight to a day.
- **HD photos:** in the send preview, choose **Default** (up to 1600 px, light) or **HD** (up to 4096 px). Photos
  used to go at their original size, sometimes tens of MB. Your choice is remembered.
- **"Forwarded many times"** shows on messages forwarded 5 times or more, and forwarding again carries the count, as
  in the official app.
- **Sticker with the background removed:** in Create sticker, tick "Remove the background" to keep only the person in
  the photo. It runs on your computer, with the same model as the camera background blur in calls.
- **Quick replies on any account:** on a regular account, create texts in Settings and use them by typing `/` at the
  start of a message. They stay on this computer only. Business accounts keep the quick replies from the phone.
- **Do not disturb on a schedule:** in Settings > Notifications, silence every day at set hours (for example, 10 PM
  to 7 AM). In a chat's panel, "Notify even in Do not disturb" makes it always notify.

## 0.1.10

Correção: emojis invisíveis em parte dos Windows 10.

- **Emojis de volta:** em alguns Windows 10, a fonte de emojis que veio na 0.1.9 era carregada mas não desenhava
  nada, e os emojis sumiam das mensagens e do seletor. Agora o Ponte testa a fonte ao abrir e, se ela não desenhar,
  usa a fonte de emojis do Windows, como antes da 0.1.9 (nesses computadores as bandeiras voltam a aparecer como
  letras).

<!-- en -->

Fix: invisible emojis on some Windows 10 computers.

- **Emojis are back:** on some Windows 10 computers, the emoji font that came with 0.1.9 loaded but drew nothing,
  and emojis disappeared from messages and from the picker. Ponte now tests the font when it opens and, if it does
  not draw, uses the Windows emoji font, as before 0.1.9 (on those computers flags show as letters again).

## 0.1.9

Rodada grande: mensagens agendadas, conversa em outra janela, busca com filtros e mais.

- **Mensagens agendadas:** no relógio ao lado da caixa de texto, escolha quando enviar. Até 25 esperando ao mesmo
  tempo, pelo menos 1 minuto à frente e 10 segundos entre um envio e outro, com os mesmos limites de uma mensagem
  digitada. Se o Ponte estiver fechado na hora, a mensagem sai assim que ele abrir, com um aviso de atraso.
- **Conversa em outra janela:** o botão no topo da conversa abre ela numa janela própria, para deixar ao lado de
  outro programa ou em outro monitor.
- **Ctrl+K** abre uma busca rápida para pular para qualquer conversa.
- **Busca com filtros:** por tipo (fotos, vídeos, documentos, links, áudios), por data e por conversa ou pessoa.
- **Arquivos neste computador:** em Configurações > Armazenamento, "Ver arquivos" mostra tudo o que foi baixado, do
  maior para o menor, para escolher o que apagar e liberar espaço (continua no WhatsApp e pode ser baixado de novo).
- **Exportar conversa** como texto ou página, pelo menu da conversa.
- **Relatar problema** em Configurações > Sobre: junta os registros (sem conteúdo de mensagens, nomes nem números)
  num arquivo em Downloads. Se o Ponte fechar sozinho, ele avisa na abertura seguinte.
- **Modo discreto** (Ctrl+Shift+D): borra a lista, as prévias e as mensagens até você passar o mouse.
- **Chamadas:** redução de ruído do microfone (ventilador, teclado) e desfoque do fundo da câmera, os dois feitos no
  próprio computador, em Configurações > Chamadas.
- **Grupos:** dá para silenciar as menções a todos (@todos) grupo por grupo.
- **Aparência e avisos:** papel de parede com uma foto sua e escolha do som do aviso.
- **Emojis e bandeiras** aparecem em qualquer Windows, com fonte de emojis própria.
- **Barra de tarefas:** clique com o botão direito no ícone do Ponte para abrir uma conversa recente.
- **Sincronização inicial 3 vezes mais rápida** ao conectar uma conta com muito histórico (só muda a gravação no
  computador; nada muda no que vai para o servidor).

<!-- en -->

A big round: scheduled messages, chats in their own window, filtered search and more.

- **Scheduled messages:** use the clock next to the text box to pick when to send. Up to 25 waiting at once, at
  least 1 minute ahead and 10 seconds between sends, with the same limits as a typed message. If Ponte is closed at
  that time, the message goes out as soon as it opens, with a late notice.
- **Chat in a new window:** the button at the top of the chat opens it in its own window, to keep next to another
  program or on another monitor.
- **Ctrl+K** opens a quick search to jump to any chat.
- **Search filters:** by type (photos, videos, documents, links, audio), by date and by chat or person.
- **Files on this computer:** in Settings > Storage, "View files" shows everything downloaded, largest first, so you
  can choose what to delete and free up space (it stays on WhatsApp and can be downloaded again).
- **Export chat** as text or a web page, from the chat menu.
- **Report a problem** in Settings > About: bundles the logs (no message content, names or numbers) into a file in
  Downloads. If Ponte closes unexpectedly, it tells you the next time it opens.
- **Discreet mode** (Ctrl+Shift+D): blurs the list, previews and messages until you hover over them.
- **Calls:** microphone noise reduction (fans, keyboard) and camera background blur, both done on your own
  computer, in Settings > Calls.
- **Groups:** mentions of everyone (@everyone) can be muted group by group.
- **Looks and notifications:** wallpaper with your own photo and a choice of notification sound.
- **Emojis and flags** show on any Windows, with a bundled emoji font.
- **Taskbar:** right-click Ponte's icon to open a recent chat.
- **Initial sync 3 times faster** when linking an account with lots of history (only how data is written on your
  computer changes; nothing changes in what goes to the server).

## 0.1.8

Correção do menu das conversas.

- O menu do botão direito numa conversa da lista ia "para trás" das outras conversas ao pressionar um item, e o
  clique não funcionava. Vinha da animação de afundar ao clicar, que também encolhia a linha inteira; agora só os
  botões afundam.

<!-- en -->

Chat menu fix.

- The right-click menu on a chat in the list went "behind" the other chats when you pressed an item, and the click
  didn't work. It came from the press animation, which also shrank the whole row; now only buttons press in.

## 0.1.7

Biblioteca do WhatsApp atualizada (whatsapp-rust 0.8.0).

- **Proteção da conta em grupos:** a biblioteca deixava de apagar os dados guardados de um grupo quando chegavam
  muitas mudanças de participantes ou de configuração. Antes, a mensagem seguinte no grupo podia disparar dezenas de
  consultas de chaves em poucos segundos, um padrão que o WhatsApp trata como robô.
- **Contas comerciais:** mensagens para empresas que usam o app junto com a API chegam também aos aparelhos delas.
- **Mídia antiga:** pedir de novo uma foto ou vídeo expirado ficou mais confiável.
- **Código-fonte completo:** a modificação do Ponte na biblioteca (quem está falando nas chamadas em grupo) agora
  acompanha o código-fonte publicado de cada versão.

<!-- en -->

WhatsApp library updated (whatsapp-rust 0.8.0).

- **Account protection in groups:** the library no longer drops a group's stored data when many participant or
  setting changes arrive. Before, the next message in the group could trigger dozens of key lookups within seconds, a
  pattern WhatsApp treats as a bot.
- **Business accounts:** messages to businesses that use the app together with the API also reach their devices.
- **Old media:** asking again for an expired photo or video is more reliable.
- **Complete source code:** Ponte's change to the library (who is speaking in group calls) now comes with each
  release's published source code.

## 0.1.6

Novas cores, emojis numa rolagem só, tiques azuis e mais movimento.

- **Novos esquemas de cores:** além dos três verdes, Oceano (azul), Ametista (roxo), Terracota, Grafite e Rosé, cada um
  com tema claro e escuro, em Configurações › Aparência.
- **Emojis:** o seletor mostra todos os emojis numa rolagem só, com o nome de cada categoria (os recentes primeiro). As
  abas pulam para a categoria e acompanham a rolagem.
- **Tiques de lida em azul**, fáceis de distinguir dos de entregue.
- **Mais movimento:** a conversa entra deslizando ao ser aberta, os painéis de dados entram pela direita, as mensagens
  novas sobem ao chegar e menus e janelas surgem com um leve impulso.
- **Notas da atualização** em Configurações: o que mudou em cada versão.
- **Correção:** numa resposta de grupo, a mensagem citada mostrava "Contato" no lugar do nome quando o autor chegava
  com outro identificador. Agora mostra o nome (ou "Você", ou o número).

<!-- en -->

New colors, emojis in a single scroll, blue ticks and more motion.

- **New color schemes:** besides the three greens, Ocean (blue), Amethyst (purple), Terracotta, Graphite and Rosé, each
  with light and dark themes, in Settings › Appearance.
- **Emojis:** the picker shows every emoji in a single scroll, with each category's name (recent ones first). The tabs
  jump to the category and follow the scroll.
- **Blue read ticks**, easy to tell apart from delivered ones.
- **More motion:** the chat slides in when opened, info panels come in from the right, new messages rise in as they
  arrive, and menus and windows pop in with a slight bounce.
- **Release notes** in Settings: what changed in each version.
- **Fix:** in a group reply, the quoted message showed "Contact" instead of the name when its author came with another
  identifier. It now shows the name (or "You", or the number).

## 0.1.5

Reações completas, idioma na primeira abertura e movimento suave.

- **Reagir com qualquer emoji:** o **+** ao lado das reações rápidas abre todos os emojis, como no app oficial. O
  seletor de emojis também ganhou o catálogo completo do Unicode, com busca em português e inglês e tom de pele. Ele
  mostra os emojis que este computador sabe desenhar: o Windows 10 não tem os mais novos, e nenhum Windows tem as
  bandeiras.
- **Ver quem reagiu:** clicar nas reações de uma mensagem mostra quem reagiu, com todas ou por emoji. A sua reação
  vem primeiro e sai com um clique.
- **Idioma na primeira abertura:** a tela de boas-vindas pergunta o idioma (português ou inglês).
- **Movimento suave:** botões mudam de cor sem salto e afundam de leve ao clicar, e menus e janelas surgem com um fade
  curto. Nada se move para quem pediu menos movimento no Windows.

<!-- en -->

Full reactions, language on first launch and smooth motion.

- **React with any emoji:** the **+** next to the quick reactions opens every emoji, like the official app. The emoji
  picker also has the full Unicode catalog now, with search in Portuguese and English and skin tones. It shows the
  emojis this computer can draw: Windows 10 lacks the newest ones, and no version of Windows has flags.
- **See who reacted:** clicking a message's reactions shows who reacted, all of them or by emoji. Your own reaction
  comes first and can be removed with one click.
- **Language on first launch:** the welcome screen asks for the language (Portuguese or English).
- **Smooth motion:** buttons change color without jumps and press in slightly when clicked, and menus and windows
  appear with a short fade. Nothing moves if you asked Windows for less motion.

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
