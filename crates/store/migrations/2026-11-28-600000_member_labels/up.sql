-- Fase 14b (F11): a etiqueta que cada pessoa escolheu para si num grupo.
CREATE TABLE member_labels (
    chat   TEXT NOT NULL,
    member TEXT NOT NULL,
    label  TEXT NOT NULL,
    at     INTEGER NOT NULL,
    PRIMARY KEY (chat, member)
) WITHOUT ROWID;
