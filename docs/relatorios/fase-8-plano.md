# Fase 8 — Grupos: plano

**Data:** 25/11/2026. A API do whatsapp-rust (`client.groups()`) cobre: `fetch_metadata`, `set_subject`,
`set_description`, `add_participants`, `remove_participants`, `promote_participants`, `demote_participants`,
`get_invite_link` (com reset), `set_locked`, `set_announce`, `set_membership_approval`, `get_membership_requests`,
`approve_membership_requests`/`reject_membership_requests`, `join_with_invite_code`, `get_invite_info`, `leave`,
`create_group`. Metadados (`GroupMetadata`): `subject`, `description`, `participants` (com `ParticipantType`
member/admin/superadmin), `is_locked`, `is_announcement`, `membership_approval`, `creation_time`, `creator`.

## Etapa 8a — Dados do grupo e administração

- **Domínio.** `GroupInfo` (nome, descrição, participantes com papel, travas, aprovação de entrada, criação) e
  `GroupAction`: nome, descrição, adicionar, remover, promover, rebaixar, trava de dados, só admins enviam, aprovação,
  link de convite (com revogação) e sair.
- **Cache.** Tabelas `groups` e `group_participants`, buscadas sob demanda, válidas por 10 min. O evento `GroupUpdate`
  da biblioteca invalida o cache (fato `GroupChanged`).
- **Motor.** `group_info(jid)` e `group_action(jid, action)` (real e simulado).
- **Núcleo.** O núcleo confere as permissões: ações de administrador só para admins, e nome e descrição respeitam a
  trava. A interface só esconde.
- **Interface.**
  - Painel "Dados do grupo", aberto pelo cabeçalho da conversa: foto, nome e descrição editáveis quando permitido,
    configurações (admins), participantes com papel e busca.
  - Menu por participante: promover, rebaixar e remover.
  - Adicionar a partir dos contatos, link de convite (copiar e revogar) e sair do grupo (com confirmação).
  - Quando só admins enviam, o compositor mostra o aviso no lugar do campo.

## Etapa 8b — Recibos em grupo, menções e mensagens de sistema

- **Recibos (C13).** Recibo por participante (tabela própria). Fica "entregue" quando todos os participantes atuais
  receberam e "lida" quando todos leram. Tela "Dados da mensagem" com quem leu.
- **Menções (C10).** "@" no compositor sugere participantes; envio com `mentioned_jid`; @nome destacado no balão.
- **Mensagens de sistema (C21, F10).** Entradas, saídas e mudanças de nome viram linhas na conversa.
- **Apagar para todos como administrador (C08).**

## Etapa 8c — Criar grupo, entrar por link e pedidos de entrada (F01, F06, F07)
