-- Fase 14b (C08): quem apagou para todos a mensagem de outra pessoa num grupo (um admin).
CREATE TABLE message_admin_revokes (
    chat   TEXT NOT NULL,
    id     TEXT NOT NULL,
    admin  TEXT NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
