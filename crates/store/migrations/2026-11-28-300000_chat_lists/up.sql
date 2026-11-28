-- Fase 14b (B08): listas de conversas (etiquetas do WhatsApp) e quem está em cada uma.
CREATE TABLE chat_lists (
    id      TEXT PRIMARY KEY NOT NULL,
    name    TEXT NOT NULL,
    deleted INTEGER NOT NULL,
    custom  INTEGER NOT NULL,
    ord     INTEGER NOT NULL,
    at      INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE chat_list_members (
    list   TEXT NOT NULL,
    chat   TEXT NOT NULL,
    member INTEGER NOT NULL,
    at     INTEGER NOT NULL,
    PRIMARY KEY (list, chat)
) WITHOUT ROWID;
