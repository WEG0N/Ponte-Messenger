-- Fase 14b (C32): etiquetas do WhatsApp Business (cor) e respostas rápidas.
ALTER TABLE chat_lists ADD COLUMN business INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chat_lists ADD COLUMN color INTEGER NOT NULL DEFAULT -1;
CREATE TABLE quick_replies (
    id       TEXT PRIMARY KEY NOT NULL,
    shortcut TEXT NOT NULL,
    message  TEXT NOT NULL,
    keywords TEXT NOT NULL,
    count    INTEGER NOT NULL,
    deleted  INTEGER NOT NULL,
    at       INTEGER NOT NULL
) WITHOUT ROWID;
