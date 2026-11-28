-- Fase 14b (B10): conversas trancadas (pasta à parte), como o celular sincroniza.
CREATE TABLE chat_locks (
    chat   TEXT PRIMARY KEY NOT NULL,
    locked INTEGER NOT NULL,
    at     INTEGER NOT NULL
) WITHOUT ROWID;
