-- Fase 4: conversas, contatos e mensagens.
-- Cada campo sincronizável guarda o próprio carimbo (*_at, ms). O mais recente vence (ponte-sync).

CREATE TABLE chats (
    jid               TEXT PRIMARY KEY NOT NULL,
    kind              TEXT NOT NULL,
    name              TEXT,
    name_at           INTEGER NOT NULL DEFAULT 0,
    seen_at           INTEGER NOT NULL DEFAULT 0,
    pinned            INTEGER NOT NULL DEFAULT 0,
    pinned_at         INTEGER NOT NULL DEFAULT 0,
    archived          INTEGER NOT NULL DEFAULT 0,
    archived_at       INTEGER NOT NULL DEFAULT 0,
    -- 0 = som ativo; -1 = silenciada para sempre; > 0 = silenciada até (ms)
    muted_until       INTEGER NOT NULL DEFAULT 0,
    muted_at          INTEGER NOT NULL DEFAULT 0,
    marked_unread     INTEGER NOT NULL DEFAULT 0,
    read_at           INTEGER NOT NULL DEFAULT 0,
    -- tudo até read_through foi lido
    read_through      INTEGER NOT NULL DEFAULT 0,
    unread_hint       INTEGER NOT NULL DEFAULT 0,
    unread_hint_at    INTEGER NOT NULL DEFAULT 0,
    deleted_at        INTEGER NOT NULL DEFAULT 0,
    cleared_at        INTEGER NOT NULL DEFAULT 0,
    -- Última mensagem guardada na própria conversa (a lista não precisa consultar `messages` por linha).
    -- É sempre a maior (ts, id, from_me) entre as mensagens presentes; recalculada ao apagar/limpar.
    last_ts           INTEGER,
    last_id           TEXT,
    last_from_me      INTEGER,
    last_kind         TEXT,
    last_body         TEXT
);

CREATE TABLE messages (
    chat      TEXT NOT NULL,
    id        TEXT NOT NULL,
    from_me   INTEGER NOT NULL,
    sender    TEXT,
    ts        INTEGER NOT NULL,
    kind      TEXT NOT NULL,
    body      TEXT,
    PRIMARY KEY (chat, id, from_me)
) WITHOUT ROWID;

CREATE INDEX messages_by_chat_ts ON messages (chat, ts DESC, id DESC, from_me DESC);
-- Contagem de não lidas: recebidas depois de um instante.
CREATE INDEX messages_incoming ON messages (chat, from_me, ts);

CREATE TABLE contacts (
    jid           TEXT PRIMARY KEY NOT NULL,
    full_name     TEXT,
    first_name    TEXT,
    contact_at    INTEGER NOT NULL DEFAULT 0,
    push_name     TEXT,
    push_name_at  INTEGER NOT NULL DEFAULT 0
);
