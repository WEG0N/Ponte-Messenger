-- Fase 10: histórico de chamadas (J08). Cada chamada é atualizada ao longo do caminho; a versão mais recente vence.
CREATE TABLE calls (
    id            TEXT PRIMARY KEY NOT NULL,
    peer          TEXT NOT NULL,
    from_me       INTEGER NOT NULL,
    video         INTEGER NOT NULL,
    grp           TEXT,
    started_ms    BIGINT NOT NULL,
    duration      INTEGER NOT NULL DEFAULT 0,
    outcome       TEXT NOT NULL,
    outcome_rank  INTEGER NOT NULL,
    at            BIGINT NOT NULL
) WITHOUT ROWID;
CREATE INDEX calls_started ON calls (started_ms DESC);
