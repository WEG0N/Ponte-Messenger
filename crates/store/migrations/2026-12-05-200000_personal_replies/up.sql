-- Rodada 0.1.11: respostas prontas pessoais (C32 em conta comum). Ficam só neste computador, no banco cifrado;
-- conta Business continua usando as respostas rápidas sincronizadas com o celular (tabela quick_replies).
CREATE TABLE personal_replies (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    shortcut TEXT NOT NULL,
    message  TEXT NOT NULL
);
