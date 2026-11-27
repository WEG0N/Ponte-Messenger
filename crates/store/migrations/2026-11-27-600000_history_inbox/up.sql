-- Fase 14b: blocos de histórico guardados antes do recibo ao celular, até serem aplicados (o celular não reenvia
-- um bloco já confirmado). Chave: SHA-256 do bloco comprimido.
CREATE TABLE history_inbox (
    key  TEXT PRIMARY KEY NOT NULL,
    data BLOB NOT NULL,
    at   INTEGER NOT NULL
) WITHOUT ROWID;
