-- Fase 14b (C18): eventos (o convite e o segredo das respostas) e as respostas de cada pessoa.
CREATE TABLE events (
    chat        TEXT NOT NULL,
    id          TEXT NOT NULL,
    creator     TEXT NOT NULL,
    name        TEXT NOT NULL,
    description TEXT,
    start_ms    INTEGER NOT NULL,
    end_ms      INTEGER,
    location    TEXT,
    join_link   TEXT,
    canceled    INTEGER NOT NULL,
    secret      BLOB NOT NULL,
    at          INTEGER NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
CREATE TABLE event_responses (
    chat      TEXT NOT NULL,
    event_id  TEXT NOT NULL,
    responder TEXT NOT NULL,
    response  TEXT NOT NULL,
    at        INTEGER NOT NULL,
    PRIMARY KEY (chat, event_id, responder)
) WITHOUT ROWID;
