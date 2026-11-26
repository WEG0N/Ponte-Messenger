-- Fase 8b: canais (H01–H06). As publicações ficam em `messages` (conversa do canal).
CREATE TABLE channels (
    jid         TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    description TEXT,
    followers   BIGINT NOT NULL DEFAULT 0,
    verified    INTEGER NOT NULL DEFAULT 0,
    role        TEXT NOT NULL,
    muted       INTEGER NOT NULL DEFAULT 0,
    invite      TEXT,
    fetched_ms  BIGINT NOT NULL,
    snap_key    TEXT NOT NULL DEFAULT '',
    left_at     BIGINT NOT NULL DEFAULT 0
) WITHOUT ROWID;

CREATE TABLE channel_posts (
    chat       TEXT NOT NULL,
    id         TEXT NOT NULL,
    server_id  BIGINT NOT NULL,
    reactions  TEXT NOT NULL DEFAULT '',
    at         BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
CREATE INDEX channel_posts_server ON channel_posts (chat, server_id);
