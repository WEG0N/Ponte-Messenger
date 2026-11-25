# Fase 8 — Grupos: relatório

**Data:** 25/11/2026 · **Situação:** implementada e conferida com o motor simulado. A validação com grupos reais fica
para a Fase 15, com os dois números de teste. O plano original está em `fase-8-plano.md`.

## O que funciona

- **Dados do grupo (F09).** Clicar no cabeçalho de uma conversa de grupo abre o painel "Dados do grupo":
  - foto, nome, descrição e "Criado por … em …";
  - participantes com o papel ("Criador do grupo", "Admin do grupo"), esta conta primeiro e depois os administradores;
  - busca nos participantes quando há mais de oito.

  O cabeçalho da conversa mostra os nomes dos participantes, como no app oficial ("Ana, Bia, mais 3, Você").
- **De onde vêm os dados.** O retrato do grupo vem do servidor e fica guardado no banco cifrado; o retrato mais recente
  vence (teste de convergência). Ele é buscado de novo:
  - quando a conversa é aberta e passaram 10 minutos;
  - quando o servidor avisa que algo mudou no grupo;
  - depois de cada ação feita aqui.
- **Ações (F02–F05, F08).** Disponíveis no painel:
  - editar nome e descrição;
  - adicionar participantes a partir dos contatos (até 20 por vez);
  - remover, promover a admin e remover como admin;
  - "Só administradores editam os dados", "Só administradores enviam mensagens" e "Aprovar novos participantes";
  - sair do grupo, com confirmação.

  **As regras ficam no núcleo** (`ponte_core_domain::group::check`), que confere cada pedido antes de ir ao WhatsApp. A
  interface só esconde o que a conta não pode fazer. As regras seguem as do app oficial:
  - só admins fazem ações de admin;
  - com a trava ligada, só admins editam os dados;
  - quem criou o grupo não pode ser removido nem rebaixado.
- **Privacidade ao adicionar (F03).** Quando a privacidade de alguém não permite que ele seja adicionado, o WhatsApp
  recusa só essa pessoa e as demais entram. O painel mostra o motivo em português e sugere mandar o link de convite.
- **Link de convite (F06).** Administradores veem o link, copiam e revogam (com confirmação).
- **Entrar por link (F06).** Em "+" → "Entrar com link de convite", a pessoa cola o link e vê o grupo antes de entrar
  (nome, descrição e tamanho). Depois entra; se a aprovação estiver ligada, o pedido fica aguardando um admin.
- **Pedidos de entrada (F07).** Quando a aprovação está ligada, os administradores veem os pedidos pendentes no painel e
  aprovam ou recusam cada um.
- **Criar grupo (F01).** Em "+" → "Novo grupo", a pessoa dá um nome e escolhe os participantes. Quem a privacidade
  impediu aparece no fim.
- **Quando não dá para enviar.** Se só admins enviam, ou se esta conta saiu ou foi removida, o compositor dá lugar ao
  aviso, como no app oficial.
- **Recibos em grupo (C13).** Cada participante manda o próprio recibo, e eles são guardados um a um.
  - A mensagem fica "entregue" quando todos os participantes atuais receberam e "lida" quando todos leram.
  - "Dados da mensagem", no menu das mensagens enviadas, mostra quem leu, quem só recebeu e quem ainda não recebeu.
  - Sem a lista de participantes, o estado fica "enviada": o app não afirma que todos leram sem saber quem são.
- **Menções (C10).**
  - **Ao escrever:** "@" no compositor sugere os participantes, com busca sem acento e navegação pelo teclado. A
    mensagem sai com o "@número" no texto e a lista de pessoas citadas, como o app oficial faz.
  - **Ao ler:** na mensagem, "@número" aparece como "@Nome" destacado, com destaque mais forte quando a menção é a esta
    conta.
- **Mensagens de sistema (C21, F10).** As mudanças no grupo viram linhas centralizadas na conversa:
  - "Ana adicionou Bia e você", "Bia saiu", "Você agora é admin do grupo", "Ana mudou o nome do grupo para …";
  - as mudanças de configuração, de descrição e de link.

  Elas vêm tanto do histórico (stubs) quanto dos avisos ao vivo. O banco guarda os identificadores, e o texto é montado
  na hora de mostrar, com os nomes atuais. Essas linhas não contam como não lidas, não geram confirmação de leitura e
  não aparecem na busca.
- **Apagar para todos como admin (C08).** Administradores podem apagar para todos a mensagem de outra pessoa no grupo,
  dentro do mesmo prazo de 2 dias.

- **Menção com grupo silenciado.** Uma menção a esta conta avisa mesmo com o grupo silenciado, como no app oficial. No
  aviso, o "@número" aparece como "@Nome".

## Medições

- **Grupo de 1 024 participantes** (o máximo do WhatsApp, critério F09 < 300 ms): gravar o retrato leva 14 ms; abrir
  os dados e as sugestões de menção, 6,5 ms (build de depuração).
- **Fumaça:** 1ª pintura 1,1 s; 82,6 MB com a janela aberta.

## Proteção da conta

Os novos limites de ritmo ficam no núcleo (`limits.rs`) e valem para qualquer tela:

| O quê | Limite |
|---|---|
| Consultar dados de grupo | 20 por minuto |
| Alterações em grupos | 10 por minuto |
| Pessoas adicionadas a grupos | 50 por hora |
| Grupos criados | 10 por dia |
| Entradas por link | 20 por dia |

A tela de entrar por link lembra que entrar em muitos grupos de desconhecidos pode levar a restrições.

## Testes

- **Domínio:**
  - regras de permissão de membro e admin, trava, só admins enviam, limites de texto e quem está fora do grupo;
  - pedidos de entrada e leitura do link de convite;
  - texto das mensagens de sistema e ida e volta da codificação.
- **Banco:**
  - o retrato mais recente vence e substitui os participantes;
  - retrato velho por tempo e por aviso do servidor;
  - agregação de recibos com todos, com quem saiu do grupo e com participantes desconhecidos;
  - linhas de sistema com nomes, fora das não lidas e da busca;
  - menções com nomes e "Você".
- **Convergência:** o teste de propriedade passou a gerar retratos de grupo, avisos, recibos por participante e menções
  em qualquer ordem e com repetições. Foi rodado com 10 000 casos.
- **Adaptador:**
  - stubs de grupo do histórico viram linhas de sistema, com "você" para esta conta;
  - LIDs são trocados pelo número dentro das linhas de sistema;
  - menções lidas do `contextInfo`;
  - um recibo por participante em grupos;
  - "@número" no texto.
- **Motor simulado:** as regras do WhatsApp nas ações, a recusa por privacidade, os pedidos de entrada, o link só para
  admin, sair, criar e entrar por convite.
- **Interface:**
  - resumo de participantes, motivo de não poder enviar e rótulos;
  - menções: dividir o texto, detectar o "@" e inserir;
  - ações da mensagem (apagar como admin, "Dados da mensagem").

## Limites conhecidos

- **Recibos e quem entra depois.** O agregado considera os participantes atuais. Quem entrou depois do envio nunca
  recebe a mensagem, e então ela não passa de "enviada" até essa pessoa sair. O app oficial guarda a lista do momento do
  envio; fazer o mesmo fica para a Fase 13, junto com o desempenho.
- **Menções em legendas.** Por enquanto as menções saem só em mensagens de texto; nas legendas de mídia, não.
- **Foto do grupo (F02, foto).** Trocar a foto precisa recortar e converter a imagem para JPEG 640×640. Fica para a
  Fase 9, junto com o perfil.
- **Ainda não feito:**
  - QR do link de convite (F06);
  - "quem pode adicionar participantes" como configuração (F05);
  - mensagens temporárias ao criar (F01);
  - etiquetas de membro (F11).
- **"Apagada por um admin".** A linha mostra só "Mensagem apagada", sem dizer que foi um admin.
