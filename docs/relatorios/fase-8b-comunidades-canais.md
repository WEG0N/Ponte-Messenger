# Fase 8b — Comunidades e canais: relatório

**Data:** 25/11/2026 · **Situação:** implementada e conferida com o motor simulado. A validação com contas reais fica
para a Fase 15. Estes itens (G01–G06, H01–H06) estavam no roteiro da Fase 8, que entregou só os grupos. O plano está em
`fase-8b-plano.md`.

## Canais (H)

- **Onde ficam.** Os canais saem da lista de conversas e ficam na aba Status, na seção "Canais", como as
  "Atualizações" do app oficial.
  - Cada canal mostra a prévia da publicação mais recente, a hora e o número de publicações novas desde a última vez
    que foi aberto.
  - A lista é atualizada no servidor ao abrir a aba. Um canal que deixou de ser seguido em outro aparelho sai da
    lista.
- **Publicações (H01).** O texto aparece com a formatação, ao lado da contagem de reações. Ao abrir, chegam as 30 mais
  recentes; "Carregar publicações anteriores" busca mais, pelo número da publicação no servidor. Publicação apagada
  pelo canal aparece como "Publicação apagada".
- **Seguir e deixar de seguir (H02).** O "+" da seção abre "Seguir canal pelo link": a pessoa cola o
  `whatsapp.com/channel/…`, vê nome, seguidores, selo de verificado e descrição, e segue. Deixar de seguir pede
  confirmação.
- **Reagir (H04).** Seis reações rápidas por publicação; a contagem do servidor aparece embaixo.
- **Silenciar e link (H06).** Silenciar ou reativar o canal e copiar o link dele.
- **Banco.** O retrato do canal fica guardado (o mais recente vence), assim como o número de cada publicação no servidor
  e a contagem de reações (a mais recente vence, em qualquer ordem).

## Comunidades (G)

- **Botão "Comunidades" (G01).** Fica na barra de ícones, com a lista das comunidades de que a conta participa.
- **Página da comunidade.** Mostra foto, nome, descrição e os grupos:
  - **Avisos (G04)** primeiro, onde só admins enviam, pela mesma regra de grupo da Fase 8;
  - depois os grupos de que participo, com "Abrir", e os outros, com "Entrar".
- **Entrar num grupo (G05).** Se o grupo pede aprovação, a tela avisa que o pedido foi enviado.
- **Criar comunidade (G02).** Com nome e descrição; o WhatsApp já cria o grupo de avisos.
- **Vincular e desvincular (G03).** Admins vinculam um grupo de que são admins e desvinculam grupos, com confirmação.
  O grupo desvinculado continua existindo.
- **Sair e desativar (G06).** Qualquer um sai da comunidade; só quem a criou pode desativá-la, com confirmação. As
  permissões são conferidas no núcleo, pelo retrato do grupo "pai".

## Proteção da conta

- **Novo limite:** no máximo 30 canais seguidos por dia.
- **Comunidades:** usam os limites de grupos, ou seja, consultas por minuto, criações e entradas por dia e alterações
  por minuto.

## Testes

- **Domínio:** links e códigos de canal; papéis.
- **Banco:**
  - canais fora da lista de conversas;
  - o retrato mais recente vence;
  - não lidas zeram ao abrir;
  - deixar de seguir e voltar a seguir;
  - número da publicação no servidor e contagem de reações (a mais recente vence);
  - publicação apagada pelo canal.
- **Motor simulado:**
  - canais seguidos, publicações paginadas pelo número no servidor, seguir e deixar de seguir, link inválido;
  - comunidade com o grupo de avisos primeiro, entrar num grupo, criar e desativar.

## Limites conhecidos

- **Mídia nas publicações:** foto e vídeo aparecem só com a legenda ou como "Foto"/"Vídeo". O download de mídia de
  canal (sem cifragem de ponta a ponta) fica para a próxima rodada.
- **Ainda não feito:**
  - diretório e busca de canais (H03): a biblioteca não tem;
  - criar e administrar canal (H05);
  - encaminhar publicação (H06);
  - votar em enquete (C17).
- **Comunidades sem guarda local:** a lista e os grupos de uma comunidade são buscados no servidor a cada abertura;
  sem conexão, a tela avisa.
- **Lista de conversas:** um grupo de comunidade ainda não mostra o nome da comunidade.
- **Pendências de comunidade:** foto da comunidade e criar grupo dentro da comunidade.
