-- Fase 14b (C15): mensagens temporárias. O temporizador de cada conversa (o mais recente vence) e o prazo de cada
-- mensagem temporária; ao vencer, a mensagem é apagada só neste computador.
CREATE TABLE chat_timers (
    chat  TEXT PRIMARY KEY NOT NULL,
    secs  INTEGER NOT NULL,
    at    INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE message_timers (
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    secs  INTEGER NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
