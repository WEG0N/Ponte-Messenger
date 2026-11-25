-- Fase 6c: fotos de perfil (E03). O arquivo fica cifrado em media/, como as mídias.
CREATE TABLE avatars (
    jid         TEXT PRIMARY KEY NOT NULL,
    -- NULL = a pessoa não tem foto (ou não permite ver): não pergunta de novo até expirar.
    file        TEXT,
    fetched_at  INTEGER NOT NULL
);
