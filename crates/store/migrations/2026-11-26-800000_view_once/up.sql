-- Fase 14b (C16): fotos e vídeos de visualização única. Só a marca: o conteúdo nunca é guardado (abre no celular).
CREATE TABLE message_view_once (
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
