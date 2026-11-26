-- Fase 14b (D10): figurinhas favoritas, pelo hash do conteúdo (a mesma figurinha recebida em várias conversas é uma só).
CREATE TABLE sticker_favorites (
    sha   TEXT PRIMARY KEY NOT NULL,
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    at    INTEGER NOT NULL
) WITHOUT ROWID;
