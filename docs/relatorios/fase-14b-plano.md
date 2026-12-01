# Fase 14b — Lacunas de paridade e pendências: plano mestre

**Data:** 26/11/2026 · **Pedido do usuário:** "faça os 3 lotes e as pendências que ficaram para trás", antes de publicar a
0.1.0. A publicação (repositório público e `gh release`) espera o fim desta fase e a confirmação do usuário.

## Como seguir

- **Ordem:** a da lista. Cada item vira código, testes (Rust e vitest), textos traduzidos (`node ../../tools/i18n-extract.cjs`
  e `en.json`) e a linha da matriz atualizada.
- **Commits por grupo**, com o pipeline completo (`bash target/logs/p10c.sh`) antes de cada um.
- **Marcação:** [ ] a fazer · [x] feito (commit) · [~] feito em parte (motivo).
- **Regras de sempre:**
  - Motor simulado para tudo que precisa de rede; dados fictícios só nele.
  - Nada de botão sem função.
  - Limitação da biblioteca fica documentada, não fingida.

## Lote 1 — uso diário

- [x] **C28 Emojis:** seletor de emojis no compositor (categorias, busca, recentes).
- [x] **D10 Enviar figurinhas:** seletor com recentes e favoritas, figurinhas recebidas reaproveitadas e envio de WebP.
  Lottie (animadas) é só exibição.
- [x] **E04 Dados do contato:** (feito: foto, nome, número, recado, galeria, grupos em comum, bloquear, denunciar) painel lateral da conversa 1:1 (foto, nome, recado, número, mídia, links e documentos
  (D15), grupos em comum, mensagens temporárias, bloquear, denunciar (E10)).
- [x] **D15 Mídia, links e documentos:** galeria por conversa (também no painel do grupo).
- [x] **C17 Enquetes:** criar, votar, ver resultados, receber. Quiz e enquetes de canal ficam para depois; o voto
  com o celular se confere na Fase 15.
  - **Desenho:** a biblioteca tem `client.polls()` (`create`, `vote`, `decrypt_vote`, `aggregate_votes`).
    - **Criação:** o segredo de 32 bytes vem em `message_context_info.message_secret`.
    - **Banco:** duas tabelas novas.
      - `polls (chat, id, creator, question, options JSON, selectable, secret)`, gravada ao receber ou criar.
      - `poll_votes (chat, poll_id, voter, options JSON, at)`, com o último voto de cada pessoa valendo.
    - **Votos recebidos:** chegam cifrados (`poll_update_message`). Para decifrar, o motor precisa do segredo e das
      opções: acrescentar ao `SyncSink` uma leitura `poll_secret(chat, id)`. O app implementa; o motor simulado guarda
      em memória.
    - **Fatos:** `SyncFact::Poll` e `SyncFact::PollVote`, com o último voto vencendo, entram no gerador do proptest.
    - **Interface:** criar (pergunta, até 12 opções, uma ou várias escolhas) pelo botão de anexo; a bolha mostra as
      opções, a contagem e quem votou, e votar manda `vote`.
- [x] **C15 Mensagens temporárias:** por conversa (24 h, 7 d, 90 d), expiração local e aviso no topo. "Manter na
  conversa" fica para depois.
- [x] **C16 Visualização única:** receber (como no app oficial do computador: aviso para abrir no celular) e
  enviar foto ou vídeo.
- [x] **C11 Fixar mensagem:** fixar e desafixar (24 h, 7 d, 30 d), com faixa no topo da conversa.
- [x] **C22 Seleção múltipla:** encaminhar, apagar, copiar e favoritar várias.
- [x] **C04 Responder em privado** (mensagem de grupo → conversa 1:1).
- [x] **B12 Mensagem para si mesmo:** a conversa própria no topo dos contatos (como no app oficial).
- [x] **C24 Contato (vCard):** exibir e enviar contato.
- [x] **C25 Localização:** exibir (link para o mapa) e localização em tempo real como a última posição.
- [x] **C31 Carregar histórico antigo:** pedir mais histórico ao celular.
- [x] **C19 Prévia de links:** gerar ao enviar (busca HTTP limitada no núcleo, respeitando K08) e exibir ao
  receber. A miniatura no envio fica para depois.

**Pendências de mensagens e conversas:**

- [x] Clicar na resposta leva à mensagem original (C03), carregando páginas antigas se preciso.
- [x] Fila offline também para reagir, editar e apagar (e favoritar e fixar).
- [x] Ler reações e favoritas vindas do histórico (e as fixações).
- [x] Juntar a mesma pessoa por LID e número (conversas duplicadas): ao descobrir o número, o que estava
  gravado pelo LID passa para o número; o que chega depois pelo LID também. Ao conectar, os LIDs antigos são
  juntados quando a biblioteca já conhece o número.
- [x] Paginar a lista de conversas no IPC: 150 por vez, mais ao rolar até o fim (ou descer com as setas).
- [x] Durabilidade dos blocos de histórico: cada bloco fica no banco cifrado antes do recibo ao celular e sai
  depois de aplicado; se o app cair antes, é aplicado na próxima conexão.

**Pendências de grupos, comunidades, canais e status:**

- [x] Trocar a foto do grupo (recorte 640×640, como o perfil).
- [x] Menções nas legendas de mídia: "@" com sugestões na janela de envio de arquivos; a legenda leva a lista
  de pessoas citadas, como o texto.
- [x] "Apagada por um admin".
- [x] Mídia nas publicações de canais: foto, vídeo, áudio e documento aparecem e baixam (vão sem cifra,
  conferidas pelo resumo do arquivo).
- [x] Foto da comunidade e criar grupo dentro da comunidade (admins, na página da comunidade).
- [x] Nome da comunidade na lista de conversas (aparece depois de abrir o grupo ou a página da comunidade).
- [x] Status: mudar a privacidade pelo Ponte (meus contatos, exceto, só com); "visto" respeitando K04.
- [x] Status: publicar de voz (microfone na aba de status) e tocar áudio no visualizador.

## Lote 2 — menos frequente

- [x] **D04 GIFs:** receber e reproduzir (loop, sem som), e enviar GIF do disco (convertido em MP4 pelo
  Windows, como o app oficial manda). Sem busca em serviços de terceiros.
- [x] **D02 Álbuns:** fotos e vídeos do mesmo álbum aparecem juntos numa grade (2×2, "+N"); duas ou mais
  enviadas de uma vez vão como álbum (sem conexão para abrir o álbum, vão soltas).
- [x] **D13 Editor antes de enviar:** "Editar" sobre a foto na prévia de envio: desenhar, texto, recortar, girar e
  desfazer; a foto editada entra no lugar da original.
- [x] **D14 Câmera do PC:** tirar foto e gravar vídeo (até 1 min, MP4 quando o WebView2 grava MP4) pela webcam;
  vai para a prévia de envio. Falta conferir no celular que o vídeo toca (Fase 15).
- [x] **D11 Criador de figurinhas:** a partir de uma imagem, com recorte (arrastar e aproximar) e texto, gerando
  WebP 512×512 de até 100 KB ("Criar figurinha" na aba de figurinhas).
- [x] **B09 Favoritos:** filtro "Favoritas" e "Adicionar às favoritas" no menu da conversa, sincronizado com o
  celular (a lista inteira; a mais recente vence).
- [x] **B08 Listas personalizadas:** criar e apagar listas ("+" nos filtros), pôr e tirar conversas pelo menu
  delas; sincronizadas com o celular como etiquetas do tipo lista.
- [x] **B10 Conversas trancadas:** "Trancar conversa" no menu; as trancadas saem da lista, da contagem e da busca
  e ficam na pasta "Conversas trancadas", aberta com o Windows Hello ou a senha do app (fecha ao sair e quando o
  app trava). O aviso de uma trancada não diz de quem nem o quê. Sincroniza com o celular.
- [x] **C18 Eventos:** a bolha mostra nome, quando, onde, link e quem vai, com Vou / Talvez / Não vou (respostas
  cifradas com o segredo do evento, pela biblioteca); "Criar evento" no campo de mensagem dos grupos.
- [x] **E06 Adicionar e editar contato pelo desktop:** "Salvar como contato" / "Editar nome" nos dados do
  contato; o nome vai também para a agenda do celular.
- [x] **E07 Código de segurança:** retomado em 01/12. Não é criptografia nova: é só o jeito de mostrar as chaves
  que a biblioteca já usa, com o mesmo algoritmo do libsignal (fingerprint numérico, versão 0 do hash, 5200
  rodadas), conferido com o vetor de teste oficial dele. A dúvida que resta é qual identificador o WhatsApp usa de
  cada lado (número ou LID); por isso a seção fica desligada (`SECURITY_CODE_READY`) até a Fase 15 comparar com o
  celular. Mostrar um código diferente faria a pessoa achar que a conversa foi interceptada.
- [x] **E10 Denunciar** (contato, grupo e mensagem), com confirmação; contato e mensagem fora de grupo também
  podem ser denunciados e bloqueados de uma vez.
- [x] **M08 Não perturbe:** nas configurações de avisos, silenciar mensagens e chamadas por 1 h, 8 h, até
  amanhã ou até desligar (a janela da chamada aparece mesmo assim). O modo Foco do Windows já segura os avisos
  do sistema sozinho.
- [x] **M06 Compartilhar do Windows:** "Enviar para" (opção nas configurações cria o atalho do usuário): os arquivos
  abrem a escolha da conversa e caem na prévia de envio, também com o app já aberto. O painel "Compartilhar"
  do Windows exigiria empacotar o app como MSIX; fica de fora.
- [x] **M04 Atalhos globais**, com o app em segundo plano: Ctrl+Alt+P traz o Ponte para a frente (opção nas
  configurações, desligada por padrão; usa o `RegisterHotKey` do Windows, sem biblioteca nova).
- [ ] **Pendências de avisos e configurações:**
  - [feito] foto da conversa no aviso (a já guardada, decifrada numa pasta que é esvaziada a cada abertura e
    apagada ao desconectar; nunca em conversa trancada nem com o app travado);
  - [feito] abrir o app fechado por um aviso antigo (ativador COM registrado pelo app em HKCU e apagado pelo
    desinstalador; o app abre na bandeja e o clique decide; com o app travado, responder só abre a janela);
  - [feito] papel de parede (seis tons, claros e escuros);
  - [feito] substituição de emoji (":)" e espaço vira 🙂; liga e desliga);
  - [feito] download automático (D16) por tipo nas configurações, e mídia expirada no servidor pedida de novo ao
    aparelho de origem (uma vez) antes de desistir;
  - [feito] teste de microfone e câmera (prévia e nível, nas configurações de conversa);
  - [feito] editar a lista "Meus contatos, exceto…" (privacidade do status).
- [ ] **Pendências de chamadas:**
  - [feito] trocar dispositivo durante a chamada (microfone, alto-falante e câmera, sem desligar);
  - [feito] indicador de quem fala: a biblioteca mistura o áudio, mas o motor recebe cada participante separado
    antes; uma alteração pequena na biblioteca vendorizada (`SpeakerTracker` em `voip/group_audio.rs`, evento
    `CallEvent::ActiveSpeaker`) mede o volume de cada um ali, com 4 testes próprios e os 592 testes de chamada da
    biblioteca passando; a interface destaca a pessoa na lista e no vídeo. Ver funcionando: Fase 15;
  - [feito] escolher o que compartilhar: um monitor ou uma janela aberta de outro programa (a janela é desenhada
    mesmo coberta por outras e encaixada no quadro com faixas pretas; minimizada, não aparece na lista);
  - 720p a 30 qps: o protocolo vai no máximo a 1280×720 a 20 qps (a biblioteca marca o tempo a 15 ou 20 qps);
    subir a câmera para 720p a 20 qps fica para testar com a câmera e a pessoa presente (Fase 15), porque a taxa
    (~2 Mbps) não se adapta à rede sozinha;
  - [feito] cancelar a espera de aprovação (o botão de desligar cancela a entrada por link).

## Lote 3 — empresas e raros

- [x] **E09 Perfil comercial** (exibir): nos dados do contato, a seção "Conta comercial" com descrição, categorias,
  endereço, e-mail e sites.
- [x] **C26 Mensagens de empresas:** botões, listas, modelos e respostas aparecem em vez de sumir; as opções ficam
  embaixo do texto e tocar numa delas responde à empresa (botão de resposta, item de lista ou resposta rápida do
  modelo); botão de link abre o endereço. Mensagens interativas novas (fluxos nativos) aparecem só como texto.
  Conferir a resposta com uma conta comercial de verdade na Fase 15.
- [x] **C32 Respostas rápidas e etiquetas** (Business): as etiquetas comerciais aparecem com cor no filtro da lista
  e no menu da conversa (pôr e tirar; criar e apagar fica no celular); "/atalho" no começo da mensagem sugere a
  resposta rápida, e as configurações criam, editam e apagam. Tudo só aparece quando a conta tem etiquetas
  comerciais ou respostas rápidas (o Business já vem com etiquetas). Conferir com conta Business na Fase 15.
- [x] **E08 Nomes de usuário:** buscar por usuário na aba de contatos ("@usuário" abre a conversa com a conta
  encontrada). A busca da biblioteca é marcada como experimental: conferir na Fase 15.
- [x] **C23 Tradução de mensagens:** conferido em 01/12: o recurso é só do celular (Android e iPhone, set/2025); o app
  oficial do Windows e o WhatsApp Web não têm. Fica fora da paridade. Texto anterior: adiado. Exige um modelo de tradução local (download de algumas centenas de MB
  por par de idiomas e conferência da licença); a biblioteca não traduz. Fica para quando houver autorização para o
  download e um modelo livre adequado.
- [x] **F11 Etiquetas de membro:** a etiqueta de cada pessoa aparece ao lado do nome dela nas mensagens do grupo;
  "Sua etiqueta neste grupo" nos dados do grupo põe ou tira a minha.
- [ ] **A09 Passkey:** adiado. Vincular por passkey exige assinar o pedido com a passkey da conta, que fica no
  celular (gerenciador de senhas do Google ou do iCloud). No Windows, isso pede o modo "celular por perto" do
  WebAuthn (Windows 11; não existe no Windows 10) e que o app se apresente com o endereço do WhatsApp Web, o que o
  Ponte não faz. O QR e o código por número continuam.
- [x] **A10 Várias contas:** até cinco contas neste computador, cada uma na sua pasta (chave, banco, mídia,
  configurações); uma em uso por vez. Configurações → Conta: trocar, adicionar (o app reabre na tela de vinculação)
  e remover uma conta que não está em uso; a tela de vinculação também volta para outra conta.
- [ ] **J09 Transferir chamada entre aparelhos:** adiado. A biblioteca não tem transferência de chamada entre
  aparelhos; documentado como limitação.

## Lacunas achadas em 01/12 (antes da 0.1.0)

Conferindo a matriz contra o código, quatro itens tinham ficado de fora e três estavam marcados como não iniciados
embora prontos (D16, M09 e o lado "para dentro" do M05). Pedido do usuário: "temos q sanar tudo antes de fazer a
versão 0.1.0".

- [x] **C20 Mensagens indecifráveis:** o evento `UndecryptableMessage` da biblioteca vira "Aguardando esta mensagem"
  (tipo `pending`); a mensagem decifrada que chega depois com o mesmo id toma o lugar, em qualquer ordem, inclusive
  na prévia da lista. Sem aviso do Windows para o "aguardando"; o aviso sai quando a de verdade chega.
- [x] **D09 Vídeo-mensagem circular:** a mídia do `ptv_message` passou a ser lida (antes nem dava para baixar) e a
  marca `RoundVideo` mostra o vídeo num círculo de 220 px.
- [x] **H05 Criar e administrar canal:** criar, editar nome, descrição e foto, apagar e publicar texto ou enquete.
  Publicar foto ou vídeo e convidar administradores ficam pelo celular (a biblioteca não tem o envio de mídia de
  canal nem o convite).
- [x] **H03 Descobrir canais:** a biblioteca cataloga as consultas do diretório do WhatsApp Web (busca e
  recomendados) e expõe o jeito de chamá-las; o diálogo "Seguir canal" pesquisa pelo nome e mostra os recomendados.
- [x] **E07 e indicador de quem fala:** ver acima, nas pendências de contatos e de chamadas.
- [x] **M05 Arrastar para fora:** arrasto nativo do Windows (`DoDragDrop` com o objeto de dados do Shell), sem
  dependência nova; a cópia decifrada fica em `media/arrastar` e é apagada na abertura seguinte. Falta conferir à
  mão, com o mouse, soltando no Explorador.

## Antes de publicar

- [x] Corrigir o `CHANGELOG.md` para listar só o que existe.
- [x] Janela "O que há de novo" na 1ª abertura de cada versão nova, com as notas do `CHANGELOG.md`
  (`tools/changelog.cjs` na compilação). Na instalação nova, não aparece.
  - [x] Notas em inglês: depois de `<!-- en -->` em cada versão do CHANGELOG; a janela mostra conforme a língua.
- [x] Textos de mensagem montados no núcleo: marcadores ("Foto"), mensagens apagadas, visualização única, títulos
  de reserva, "Você" e as linhas de sistema dos grupos saem no idioma da interface (`ponte_core_domain::lang`).
- [x] Pipeline completo, revisão visual das telas novas e o pacote de fontes conferido.
  - [x] Pipeline completo verde depois do último item (A10) e de novo depois das correções da revisão visual.
  - [x] Pacote de fontes (`tools/source-bundle.ps1`): sem chaves nem configurações locais; o caminho da pasta do
    usuário saiu dos relatórios e logs dos protótipos. O histórico do git foi reescrito (30/11) para tirar esses
    caminhos também dos commits antigos; o código no topo ficou idêntico.
  - [x] Revisão visual das telas novas (30/11), temas claro e escuro, janela larga e estreita, com o roteiro
    `PONTE_SIM_SCRIPT=business` do motor simulado (etiquetas, respostas rápidas e mensagens de empresa fictícias),
    navegando por teclado e acessibilidade, sem mouse. Corrigido: na janela estreita a caixa de mensagem ficava
    espremida pelos ícones (câmera, enquete, evento e contato agora vão para "Mais opções" quando falta espaço); o
    menu da conversa passou a mostrar a cor de cada etiqueta comercial. A escolha de janela na chamada não foi
    fotografada (a chamada simulada liga o microfone): fica para a Fase 15, com a pessoa presente.
- [x] Primeira pintura: com a máquina ociosa, 1,19 s e 1,22 s (meta 1,5 s). Marcos do log: núcleo, chave e banco
  ~170–230 ms; bandeja ~20 ms; criar a janela do WebView2 ~600 ms (a maior parte, com o perfil do WebView2 criado do
  zero, como no teste de fumaça); página carregada ~70–100 ms depois. Os 1,6–1,7 s vistos antes vieram sempre logo
  depois de compilar, com o executável recém-gerado (o antivírus inspeciona binários novos) e a máquina carregada.
  O pacote principal também ficou 16% menor (janelas sob demanda).
