-- Fase 5b: respostas, reações, edições, apagadas e favoritas.
-- Cada interação fica numa tabela própria, porque pode chegar antes da mensagem a que se refere.

ALTER TABLE messages ADD COLUMN quoted_id TEXT;
ALTER TABLE messages ADD COLUMN quoted_sender TEXT;
ALTER TABLE messages ADD COLUMN quoted_from_me INTEGER;
ALTER TABLE messages ADD COLUMN quoted_preview TEXT;

-- Reação de cada pessoa (reactor = 'me' para esta conta); emoji NULL = removida.
CREATE TABLE reactions (
    chat       TEXT NOT NULL,
    target_id  TEXT NOT NULL,
    reactor    TEXT NOT NULL,
    emoji      TEXT,
    at         INTEGER NOT NULL,
    PRIMARY KEY (chat, target_id, reactor)
) WITHOUT ROWID;

CREATE TABLE message_edits (
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    body  TEXT NOT NULL,
    at    INTEGER NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;

-- Apagadas para todos: o conteúdo sai do disco; o registro impede que volte.
CREATE TABLE message_revokes (
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    at    INTEGER NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;

-- Apagadas só para mim: a mensagem some e não volta, mesmo que chegue de novo pelo histórico.
CREATE TABLE message_tombstones (
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;

CREATE TABLE message_stars (
    chat     TEXT NOT NULL,
    id       TEXT NOT NULL,
    starred  INTEGER NOT NULL,
    at       INTEGER NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
