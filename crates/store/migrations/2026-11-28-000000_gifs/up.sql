-- Fase 14b (D04): vídeos que são GIF (tocam em loop, sem som).
CREATE TABLE message_gifs (
    chat TEXT NOT NULL,
    id   TEXT NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
