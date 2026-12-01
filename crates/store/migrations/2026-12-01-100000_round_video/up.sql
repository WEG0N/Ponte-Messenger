-- Fase 14b (D09): vídeo-mensagem circular (o app oficial manda como `ptv_message`).
CREATE TABLE message_round (
    chat TEXT NOT NULL,
    id   TEXT NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
