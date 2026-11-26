# Fase 8b — Comunidades e canais: plano

**Data:** 25/11/2026. Os itens G01–G06 e H01–H06 estavam no roteiro da Fase 8, que entregou só os grupos (F). São
feitos depois da Fase 9.

## Canais (H)

- **Fora da lista de conversas.** Como no app oficial, os canais (`@newsletter`) ficam na aba de atualizações (a aba
  Status ganha a seção "Canais") e saem da lista de conversas.
- **Biblioteca:**
  - `newsletter().list_subscribed`, `get_metadata` e `get_messages(jid, n, antes)`, com o `server_id`;
  - `join` e `leave`, `set_follower_mute`, `send_reaction(server_id)`;
  - `get_metadata_by_invite` (link `whatsapp.com/channel/CÓDIGO`).
- **Banco:**
  - tabela `channels`: retrato com nome, descrição, seguidores, verificado, papel e silenciado; o mais recente vence;
  - tabela `channel_posts` (`server_id` por publicação), com as publicações na tabela `messages` (conversa do canal).
- **H01.** Lista de canais seguidos e publicações do canal, com rolagem para as mais antigas.
- **H02.** Seguir (pelo link) e deixar de seguir.
- **H04.** Reações às publicações (reações rápidas). Votar em enquete depende de C17, ainda não feito.
- **H06.** Silenciar e copiar o link do canal.
- **Ficam documentados:** H03 (diretório e busca: a biblioteca não tem) e H05 (criar e administrar: fica para depois,
  porque o desktop oficial também só mostra parte disso).

## Comunidades (G)

- **Biblioteca:**
  - `community().list_participating`, `get_subgroups` (com `is_default_sub_group` = avisos) e `join_subgroup`;
  - `create`, `link_subgroups`, `unlink_subgroups` e `deactivate`;
  - sair pelo `leave` de cada grupo.
- **G01.** Botão "Comunidades" na barra de ícones, com a lista de comunidades e os grupos de cada uma: avisos
  primeiro, depois os grupos de que participo e, por fim, os grupos em que dá para entrar.
- **G02.** Criar comunidade (nome e descrição).
- **G03.** Admin vincula um grupo de que é admin e desvincula grupos.
- **G04.** O grupo de avisos abre como conversa; só admins enviam, o que já funciona pela regra de "só admins enviam".
- **G05.** Entrar num grupo da comunidade; se o grupo pede aprovação, fica aguardando.
- **G06.** Sair da comunidade (sai do grupo de avisos e dos grupos) e desativar a comunidade (só o dono).
- **Na lista de conversas,** o grupo da comunidade mostra o nome da comunidade.
