-- Fase 14b (C11): mensagens fixadas na conversa. `until` = até quando (0 = desafixada); o mais recente vence.
CREATE TABLE message_pins (
    chat   TEXT NOT NULL,
    id     TEXT NOT NULL,
    until  INTEGER NOT NULL,
    at     INTEGER NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
