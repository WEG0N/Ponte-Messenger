-- Fase 8: grupos. Retrato dos dados do grupo (o mais recente vence), participantes, recibos por participante
-- (C13) e menções (C10).
CREATE TABLE groups (
    jid            TEXT PRIMARY KEY NOT NULL,
    subject        TEXT,
    description    TEXT,
    description_id TEXT,
    creator        TEXT,
    created_ms     BIGINT,
    locked         INTEGER NOT NULL DEFAULT 0,
    announce       INTEGER NOT NULL DEFAULT 0,
    approval       INTEGER NOT NULL DEFAULT 0,
    all_can_add    INTEGER NOT NULL DEFAULT 0,
    -- Quando o retrato foi buscado; 0 = nunca (só se sabe que ficou velho).
    fetched_ms     BIGINT NOT NULL DEFAULT 0,
    -- Desempate determinístico entre dois retratos do mesmo instante.
    snap_key       TEXT NOT NULL DEFAULT '',
    -- Último aviso de mudança vindo do servidor: retrato com fetched_ms menor está velho.
    stale_at       BIGINT NOT NULL DEFAULT 0
) WITHOUT ROWID;

CREATE TABLE group_members (
    grp   TEXT NOT NULL,
    jid   TEXT NOT NULL,
    role  TEXT NOT NULL,
    me    INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (grp, jid)
) WITHOUT ROWID;

CREATE TABLE group_receipts (
    chat        TEXT NOT NULL,
    id          TEXT NOT NULL,
    participant TEXT NOT NULL,
    status      INTEGER NOT NULL,
    PRIMARY KEY (chat, id, participant)
) WITHOUT ROWID;

CREATE TABLE message_mentions (
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    token TEXT NOT NULL,
    jid   TEXT NOT NULL,
    PRIMARY KEY (chat, id, token)
) WITHOUT ROWID;
