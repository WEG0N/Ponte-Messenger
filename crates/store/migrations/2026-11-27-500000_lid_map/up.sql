-- Fase 14b: a mesma pessoa por LID e por número. O primeiro número conhecido de cada LID; o que chega pelo LID
-- depois disso vai para a conversa do número.
CREATE TABLE lid_map (
    lid TEXT PRIMARY KEY NOT NULL,
    pn  TEXT NOT NULL
) WITHOUT ROWID;
