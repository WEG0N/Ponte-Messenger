-- Fase 14b (D02): fotos e vídeos que fazem parte de um álbum.
CREATE TABLE message_albums (
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    album TEXT NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
