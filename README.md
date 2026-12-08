<p align="center">
  <img src="apps/desktop/src-tauri/icons/128x128.png" width="96" alt="">
</p>

<h1 align="center">Ponte Messenger</h1>

<p align="center">
  Cliente desktop independente para WhatsApp no Windows: leve, nativo e em português.<br>
  <strong>Não é um produto oficial do WhatsApp nem da Meta.</strong>
</p>

<p align="center">
  <a href="https://github.com/WEG0N/Ponte-Messenger/releases/latest"><strong>Baixar a versão mais recente</strong></a>
  · <a href="https://weg0n.github.io/Ponte-Messenger/">Site</a>
  · <a href="#recursos">Recursos</a>
  · <a href="#instalação">Instalação</a>
  · <a href="#privacidade-e-segurança">Privacidade</a>
  · <a href="#compilar-a-partir-do-código">Compilar</a>
  · <a href="#english">English</a>
</p>

![Ponte Messenger com uma conversa aberta](docs/imagens/demo/01-conversa.png)

> As imagens desta página foram feitas com o **motor simulado** do Ponte, que mostra só conversas e pessoas
> fictícias (por isso a faixa "Motor simulado" no topo). No uso normal essa faixa não aparece.

## O que é

O Ponte Messenger conecta ao WhatsApp como um **aparelho conectado**, do mesmo jeito que o WhatsApp Web: o celular
continua sendo a conta principal e o Ponte aparece em *Aparelhos conectados*. O núcleo é escrito em Rust e a
interface usa Tauri 2 com React, então o app abre rápido, ocupa pouca memória e funciona como um programa do Windows
de verdade: bandeja, avisos com resposta direta, iniciar com o Windows, atalhos de teclado e arrastar arquivos de e
para o Explorador.

<table>
  <tr>
    <td><img src="docs/imagens/demo/02-conversa-escuro.png" alt="Conversa no tema escuro"></td>
    <td><img src="docs/imagens/demo/06-agendar.png" alt="Agendar uma mensagem"></td>
  </tr>
  <tr>
    <td align="center">Tema escuro, paleta Floresta</td>
    <td align="center">Mensagens agendadas</td>
  </tr>
  <tr>
    <td><img src="docs/imagens/demo/09-filtros.png" alt="Filtros da busca"></td>
    <td><img src="docs/imagens/demo/07-ctrlk.png" alt="Busca rápida de conversas com Ctrl+K"></td>
  </tr>
  <tr>
    <td align="center">Busca com filtros por tipo, data e conversa</td>
    <td align="center">Ctrl+K para pular para qualquer conversa</td>
  </tr>
  <tr>
    <td><img src="docs/imagens/demo/03-cartao-perfil.png" alt="Cartão de perfil aberto pela foto na lista"></td>
    <td><img src="docs/imagens/demo/04-dados-contato.png" alt="Painel de dados do contato"></td>
  </tr>
  <tr>
    <td align="center">Cartão de perfil: mensagem, voz, vídeo e dados</td>
    <td align="center">Dados do contato</td>
  </tr>
</table>

## Recursos

- **Conversas:** vinculação por QR ou por código no número, conversas e contatos sincronizados, respostas,
  encaminhamento, edição, apagar, reações, menções, enquetes, eventos, mensagens temporárias, fixar, favoritas, listas,
  conversas trancadas, mensagens agendadas e conversa em outra janela (que pode ficar sempre por cima). Ctrl+clique ou
  Shift+clique marca várias conversas para ler, silenciar ou arquivar de uma vez. Ao abrir, a divisória "N mensagens não lidas"
  mostra onde você parou, e arquivar, apagar para mim ou sair de um grupo tem **Desfazer** por alguns segundos.
  Os anexos ficam no botão +, como no app oficial, e dá para enviar a localização. Selecionar texto no campo mostra a
  barra de formatação. Pix, boleto, CPF e CEP numa mensagem copiam com um clique, datas com horário vão para a agenda
  do Windows, o botão @ pula para as menções a você e a conversa reabre onde você parou de ler.
- **Busca:** global, com filtros por tipo, data e conversa, e o resultado abre a conversa já na mensagem; dentro da
  conversa, com anterior e próximo e um calendário para ir direto a um dia; a estrela no topo da lista reúne as
  mensagens favoritas; Ctrl+K para pular para qualquer conversa; e as mensagens de voz transcritas também entram na
  busca.
- **Mídia:** fotos em qualidade Padrão ou HD, vídeos, álbuns, GIFs, documentos, editor de imagem antes de enviar,
  câmera do PC, cortar vídeo (e tirar o som) antes de enviar e arrastar arquivos de e para o Explorador. No painel de
  mídia, PDFs mostram a primeira página. Texto muito grande colado pode ir como arquivo .txt. A conversa pode ser
  salva em PDF, com fotos e datas. Vídeos podem tocar numa janela flutuante, mensagens de voz podem ser salvas em MP3
  e os participantes de um grupo saem numa planilha.
- **Tradução:** traduz mensagens no próprio computador, com um modelo baixado só se você ativar, inclusive o que você
  escreve, antes de enviar.
- **Mensagens de voz:** pausar e retomar a gravação, ouvir antes de enviar, player que continua tocando ao trocar de
  conversa, velocidade 1×/1,5×/2×, a próxima tocando em seguida e transcrição feita no próprio computador. Também
  vídeo-mensagens circulares.
- **Figurinhas:** criador de figurinhas com texto, com o fundo recortado sozinho (só a pessoa da foto) e com som,
  feito no computador; figurinhas com som tocam ao clicar; coleções e busca por emoji.
- **Respostas prontas:** digite `/` no começo da mensagem. Na conta Business são as do celular; na conta comum ficam
  só neste computador.
- **Grupos, comunidades, canais** (seguir, buscar, criar e publicar) **e status.**
- **Chamadas:** voz e vídeo, individuais e em grupo, compartilhar a tela, reações, mão levantada, destaque de quem
  está falando, indicador de qualidade da conexão, links de chamada, redução de ruído do microfone e desfoque do fundo
  da câmera. Vídeo de celular em pé
  aparece em pé, e as configurações têm teste de alto-falante e de microfone.
- **WhatsApp Business:** etiquetas, respostas rápidas e mensagens com botões.
- **Avisos:** resposta direta pelo aviso do Windows, Não perturbe por um tempo ou todo dia num horário (com conversas
  que avisam mesmo assim) e o modo Foco do Windows respeitado. O menu da bandeja mostra a conexão e tem "Não
  perturbe por 1 hora" e "Marcar tudo como lido".
- **Privacidade:** controles da conta (visto por último, foto, recado, confirmação de leitura), contatos bloqueados,
  bloqueio do app com Windows Hello ou senha e modo discreto (Ctrl+Shift+D), que borra a lista e as mensagens até
  você passar o mouse. O modo apresentação (Ctrl+Shift+A, e sozinho ao compartilhar a tela) esconde o texto dos
  avisos e liga o modo discreto.
- **Aparência:** paletas próprias em verde e outras cores, a paleta Clássico com as cores clássicas do app oficial,
  tema claro e escuro, papel de parede com desenhos próprios, zoom, tamanho do texto das mensagens à parte e interface
  em português e inglês. As Configurações abrem com o seu perfil, uma busca e a lista de seções.
- **Atualização automática:** as versões são assinadas, e nada é instalado sem você pedir.

A lista completa, item por item e com o estado de cada um, está na
[matriz de paridade](docs/02-matriz-paridade.md).

## Instalação

Requisitos: Windows 10 ou 11, 64 bits. O WebView2 já vem no Windows 11. No Windows 10, se faltar, o instalador
instala.

1. Baixe `PonteMessenger_<versão>_x64-setup.exe` na [página de versões](https://github.com/WEG0N/Ponte-Messenger/releases/latest).
2. Abra o instalador. Ele instala só para o seu usuário e não pede senha de administrador.
3. O instalador ainda não tem assinatura de código da Microsoft, então o Windows pode mostrar "O Windows protegeu o
   computador". Clique em **Mais informações** e depois em **Executar assim mesmo**.

Para conferir se o arquivo é o mesmo que foi publicado, compare o resultado deste comando com o `SHA256SUMS.txt` da
versão:

```powershell
Get-FileHash .\PonteMessenger_<versão>_x64-setup.exe -Algorithm SHA256
```

### Vincular ao celular

1. No celular, abra o WhatsApp e vá em **Aparelhos conectados** › **Conectar um aparelho**.
2. Aponte a câmera para o QR que aparece no Ponte. Se preferir, escolha **Vincular com número de telefone** no Ponte
   e digite no celular o código mostrado.
3. As conversas recentes chegam em alguns instantes. Para desconectar, use **Configurações** › **Desconectar este
   computador** no Ponte ou *Aparelhos conectados* no celular.

### Atualizações

O Ponte procura versões novas uma vez por dia (dá para desligar em Configurações) e também pelo botão
**Procurar atualizações**. Uma versão só é instalada se a assinatura dela confere com a chave embutida no app.

## Privacidade e segurança

- **Criptografia de ponta a ponta:** feita pela biblioteca [whatsapp-rust](https://github.com/oxidezap/whatsapp-rust),
  no mesmo protocolo do WhatsApp. O Ponte não implementa criptografia própria.
- **Dados neste computador:** conversas, contatos e mídia ficam num banco cifrado (SQLCipher), com a chave protegida
  pelo Windows (DPAPI) e presa à sua conta de usuário.
- **Sem dados de uso:** o Ponte não envia estatísticas nem relatórios a ninguém. Fora os servidores do WhatsApp, ele
  só acessa o GitHub (atualizações), o Hugging Face (os modelos de transcrição e de tradução, se você ativar), o site de um link que
  você recebe (para a prévia) e o OpenStreetMap (mapas de localização). A sua localização atual só é pedida ao
  serviço de localização do Windows quando você escolhe enviá-la.
- **Registros sem dados pessoais:** os logs locais nunca guardam conteúdo de mensagens, nomes nem números. O
  "Relatar problema" (Configurações › Ajuda e sobre) só junta esses registros num arquivo em Downloads, para você mandar se
  quiser; nada sai sozinho.
- **Proteção da conta:** limites de envio, encaminhamento e criação de canais parecidos com os do app oficial, para
  reduzir o risco de restrição ([ADR 0011](docs/adr/0011-reduzir-risco-de-restricao.md)).

> **Atenção:** o Ponte é um cliente não oficial. Os termos de uso do WhatsApp não preveem clientes de terceiros, e
> existe o risco de a conta ser restringida. Use por sua conta e risco.

## Compilar a partir do código

Pré-requisitos: Visual Studio Build Tools (MSVC e Windows SDK), Rust via rustup, Node.js 24, Strawberry Perl
(portátil em `tools/strawberry-perl/` ou instalado) e WebView2 Runtime.

```powershell
. .\tools\dev-env.ps1
```

```powershell
.\tools\fetch-vendor.ps1
```

```powershell
cargo test --workspace
```

```powershell
cd apps\desktop; npm ci; npm test; npx tauri build --no-bundle
```

```powershell
.\tools\smoke.ps1 -Exe "$env:CARGO_TARGET_DIR\release\ponte.exe"
```

O pipeline completo (formatação, testes, lint, build de release, teste de fumaça e revisão visual) está em
`tools/pipeline.sh`. A revisão visual (`tools/visual.ps1`) abre o app com o motor simulado, fotografa as telas
principais pelo próprio WebView2 e compara com as fotos da última versão publicada, num relatório em
`target/visual/relatorio.html`.

Para abrir sem conectar ao WhatsApp, com conversas fictícias, defina `$env:PONTE_ENGINE = 'sim'` antes de abrir o
app. A interface sempre avisa quando o motor simulado está ligado.

### Estrutura

```
crates/
  core-domain/     tipos de domínio, sem IO
  telemetry/       logs com redação obrigatória de dados pessoais
  security/        chave mestra protegida por DPAPI, derivação de subchaves (HKDF)
  store/           banco cifrado (SQLCipher) e migrações
  sync/            conversas, mensagens e mídia no banco local
  wa-adapter/      camada entre o Ponte e o whatsapp-rust
  wa-engine-sim/   motor simulado para testes e demonstração
  audio/           captura, reprodução e processamento de áudio das chamadas
  video/           câmera, codificação e compartilhamento de tela
  transcribe/      transcrição de áudio no próprio computador
  translate/       tradução de mensagens no próprio computador
apps/desktop/      app Tauri 2 (src-tauri/) e React (src/)
tools/             ambiente, pipeline, teste de fumaça, revisão visual, versão e pacote de código-fonte
vendor/            whatsapp-rust no commit de vendor/WHATSAPP_RUST_REV, com as modificações do Ponte em vendor/patches/
```

### Documentos

- [Arquitetura](docs/03-arquitetura-definitiva.md) e [decisões (ADRs)](docs/adr/README.md)
- [Matriz de paridade funcional](docs/02-matriz-paridade.md)
- [Roteiro de homologação](docs/roteiro-homologacao.md)
- [Notas de versão](CHANGELOG.md)

## Licença

O código do Ponte Messenger está sob a [MIT](LICENSE). O programa distribuído, com todas as dependências, é oferecido
nos termos da [AGPL-3.0](LICENSES/AGPL-3.0.txt), com o código-fonte completo de cada versão anexado à página da
versão. O motivo é a cadeia criptográfica do whatsapp-rust: veja o [NOTICE](NOTICE) e o
[ADR 0012](docs/adr/0012-distribuicao-agpl-com-codigo-fonte.md).

O Ponte Messenger é um cliente independente. Não é afiliado, patrocinado nem aprovado pelo WhatsApp ou pela Meta.
"WhatsApp" é uma marca da WhatsApp LLC, citada aqui só para dizer com qual serviço o Ponte conecta.

---

## English

**Ponte Messenger** is an independent WhatsApp desktop client for Windows, with a Rust core and a Tauri 2 + React
interface. It links as a *linked device*, like WhatsApp Web, and supports chats, media (Default or HD photos),
groups, communities, channels, status, voice and video calls (1:1 and group, with screen sharing, noise reduction and
background blur), scheduled messages, search with filters and inside a chat (with jump to a date), voice messages you
can pause and preview before sending, a sticker maker that removes the background on your computer, quick replies on
any account, Do not disturb on a schedule, starred messages, an unread divider, Undo for archive and delete, a tray
menu with Do not disturb and Mark all as read, PDF previews, a separate message text size, speaker and microphone
tests, a Classic palette with the official app's colors, a searchable Settings screen, on-device message translation,
stickers with sound and sticker packs, chats saved as PDF, video trimming before sending, multi-select in the chat
list, call quality bars, an always-on-top chat window, a presentation mode, a + attachment menu, location sharing, a
formatting bar, one-click copy of Pix codes and bank slips, dates added to the Windows calendar, jump to mentions,
reopening chats where you left off, search inside transcribed voice messages, translate before sending, a floating
video window, voice messages saved as MP3, group members exported to a spreadsheet, hiding Ponte from screen
captures, a battery mode, WhatsApp Business labels, app lock with Windows Hello, a discreet mode, an encrypted local database, signed
automatic updates, and a Portuguese and English interface.

- **Download:** [latest release](https://github.com/WEG0N/Ponte-Messenger/releases/latest) ·
  [website](https://weg0n.github.io/Ponte-Messenger/). The installer is not
  code-signed yet, so Windows SmartScreen may warn you: choose *More info* › *Run anyway*.
- **Privacy:** end-to-end encryption comes from the whatsapp-rust library (no custom cryptography). No usage data is
  sent anywhere, and local logs never contain message content, names or numbers.
- **Warning:** this is an unofficial client, and using it may put your account at risk of restriction.
- **License:** source code under MIT; the distributed program under AGPL-3.0, with full source for every release.

Not affiliated with, sponsored or endorsed by WhatsApp or Meta.
