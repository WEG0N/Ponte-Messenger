-- Fase 14b (C17): enquetes e votos. O segredo decifra os votos (fica no banco cifrado, como as chaves de mídia).
CREATE TABLE polls (
    chat        TEXT NOT NULL,
    id          TEXT NOT NULL,
    creator     TEXT NOT NULL,
    question    TEXT NOT NULL,
    options     TEXT NOT NULL,
    selectable  INTEGER NOT NULL,
    secret      BLOB NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;

CREATE TABLE poll_votes (
    chat     TEXT NOT NULL,
    poll_id  TEXT NOT NULL,
    voter    TEXT NOT NULL,
    options  TEXT NOT NULL,
    at       INTEGER NOT NULL,
    PRIMARY KEY (chat, poll_id, voter)
) WITHOUT ROWID;
