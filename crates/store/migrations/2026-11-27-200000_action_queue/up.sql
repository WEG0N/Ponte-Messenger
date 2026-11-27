-- Fase 14b: ações sobre mensagens feitas sem conexão (reagir, editar, apagar, favoritar, fixar). Ficam aqui até
-- reconectar; uma por tipo e mensagem (a mais recente vence: reagir e tirar a reação vira só a última).
CREATE TABLE action_queue (
    chat      TEXT NOT NULL,
    id        TEXT NOT NULL,
    kind      TEXT NOT NULL,
    action    TEXT NOT NULL,
    from_me   INTEGER NOT NULL,
    sender    TEXT,
    ts        INTEGER NOT NULL,
    at        INTEGER NOT NULL,
    attempts  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chat, id, kind)
) WITHOUT ROWID;
