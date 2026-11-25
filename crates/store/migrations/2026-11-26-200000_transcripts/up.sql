-- Fase 9: transcrição local de mensagens de voz (D08). O texto sai junto com a mensagem.
CREATE TABLE transcripts (
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    body  TEXT NOT NULL,
    at    BIGINT NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;

-- Mensagem apagada (para mim, conversa limpa ou apagada): a transcrição vai junto.
CREATE TRIGGER transcripts_follow_delete AFTER DELETE ON messages BEGIN
    DELETE FROM transcripts WHERE chat = old.chat AND id = old.id;
END;
