-- Fase 6e: mensagens encaminhadas (C05).
CREATE TABLE message_forwarded (
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
