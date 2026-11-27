-- Fase 14b (G01): de qual comunidade cada grupo faz parte e o nome das comunidades, para a lista de conversas.
CREATE TABLE group_parents (
    chat    TEXT PRIMARY KEY NOT NULL,
    parent  TEXT,
    at      INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE community_names (
    jid   TEXT PRIMARY KEY NOT NULL,
    name  TEXT NOT NULL,
    at    INTEGER NOT NULL
) WITHOUT ROWID;
