-- Fase 9: status (I01–I09). Os status ficam em `messages` (conversa `status@broadcast`); aqui, o que é só deles.
ALTER TABLE messages ADD COLUMN quoted_status INTEGER NOT NULL DEFAULT 0;

-- Status já vistos (aqui ou em outro aparelho desta conta).
CREATE TABLE status_views (
    id  TEXT PRIMARY KEY NOT NULL
) WITHOUT ROWID;

-- Status de uma pessoa silenciados (sincronizado com o celular; o mais recente vence).
CREATE TABLE status_mutes (
    jid    TEXT PRIMARY KEY NOT NULL,
    muted  INTEGER NOT NULL,
    at     BIGINT NOT NULL
) WITHOUT ROWID;

-- Aparência de um status de texto.
CREATE TABLE status_style (
    id          TEXT PRIMARY KEY NOT NULL,
    background  BIGINT NOT NULL,
    font        INTEGER NOT NULL
) WITHOUT ROWID;

-- Para quem cada status desta conta foi enviado (apagar precisa da mesma lista).
CREATE TABLE status_sent (
    id          TEXT PRIMARY KEY NOT NULL,
    recipients  TEXT NOT NULL
) WITHOUT ROWID;
