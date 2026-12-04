-- Mensagens agendadas: este computador envia na hora marcada (ou assim que o Ponte abrir, se estava fechado).
CREATE TABLE scheduled_messages (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    chat       TEXT NOT NULL,
    body       TEXT NOT NULL,
    due_ms     INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    -- Id da mensagem enviada e quando saiu (NULL = ainda esperando).
    sent_id    TEXT,
    sent_ms    INTEGER
);
CREATE INDEX scheduled_pending ON scheduled_messages (due_ms) WHERE sent_ms IS NULL;
