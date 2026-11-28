-- Fase 14b (B09): conversas favoritas, como o celular sincroniza (a lista inteira, em JSON; a mais recente vence).
CREATE TABLE favorites (
    id   INTEGER PRIMARY KEY CHECK (id = 1),
    list TEXT NOT NULL,
    at   INTEGER NOT NULL
);
