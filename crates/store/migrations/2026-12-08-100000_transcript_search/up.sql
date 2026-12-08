-- 0.1.14: a busca acha o que foi dito em mensagens de voz já transcritas. A transcrição entra no índice de texto
-- no lugar do corpo (mensagem de voz não tem texto); legenda, se houver, continua sendo o que se busca.

-- Gravada ou trocada (INSERT OR REPLACE não dispara o gatilho de apagar): tira a versão anterior e põe a nova.
CREATE TRIGGER transcripts_fts_insert AFTER INSERT ON transcripts BEGIN
    DELETE FROM messages_fts WHERE rowid IN
        (SELECT r.rid FROM message_rowids r JOIN messages m
           ON m.chat = r.chat AND m.id = r.id AND m.from_me = r.from_me
         WHERE r.chat = new.chat AND r.id = new.id AND m.body IS NULL);
    INSERT INTO messages_fts (rowid, body)
        SELECT r.rid, new.body FROM message_rowids r JOIN messages m
          ON m.chat = r.chat AND m.id = r.id AND m.from_me = r.from_me
        WHERE r.chat = new.chat AND r.id = new.id AND m.body IS NULL AND new.body <> '';
END;

CREATE TRIGGER transcripts_fts_delete AFTER DELETE ON transcripts BEGIN
    DELETE FROM messages_fts WHERE rowid IN
        (SELECT r.rid FROM message_rowids r JOIN messages m
           ON m.chat = r.chat AND m.id = r.id AND m.from_me = r.from_me
         WHERE r.chat = old.chat AND r.id = old.id AND m.body IS NULL);
END;

-- O corpo da mensagem foi regravado (por exemplo, a mesma mensagem chegando de novo): sem texto, a transcrição
-- volta para o índice em vez de sumir da busca.
DROP TRIGGER messages_fts_update;
CREATE TRIGGER messages_fts_update AFTER UPDATE OF body ON messages BEGIN
    DELETE FROM messages_fts WHERE rowid IN
        (SELECT rid FROM message_rowids WHERE chat = old.chat AND id = old.id AND from_me = old.from_me);
    INSERT INTO messages_fts (rowid, body)
        SELECT r.rid, COALESCE(e.body, new.body, t.body) FROM message_rowids r
        LEFT JOIN message_edits e ON e.chat = new.chat AND e.id = new.id
        LEFT JOIN transcripts t ON t.chat = new.chat AND t.id = new.id
        WHERE r.chat = new.chat AND r.id = new.id AND r.from_me = new.from_me
          AND COALESCE(new.body, t.body) IS NOT NULL;
END;

-- As que já existem entram no índice.
INSERT INTO messages_fts (rowid, body)
    SELECT r.rid, t.body FROM transcripts t
    JOIN message_rowids r ON r.chat = t.chat AND r.id = t.id
    JOIN messages m ON m.chat = r.chat AND m.id = r.id AND m.from_me = r.from_me
    WHERE m.body IS NULL AND t.body <> '';
