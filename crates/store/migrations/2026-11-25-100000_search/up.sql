-- Fase 5c: busca nas mensagens (C29, C30). Índice FTS5 dentro do banco cifrado, mantido por gatilhos:
-- mensagem nova, editada, apagada (para todos ou para mim) e conversa limpa refletem na busca na hora.
-- Sem acentos na comparação ("acao" acha "ação").

-- `messages` não tem rowid; esta tabela dá um número estável a cada mensagem para o índice. O número segue o
-- horário (ts × 1000 + posição dentro do mesmo milissegundo): o FTS5 percorre do mais novo para o mais antigo e
-- para quando acha o bastante, mesmo para termos que aparecem em quase todas as mensagens.
CREATE TABLE message_rowids (
    rid      INTEGER PRIMARY KEY,
    chat     TEXT NOT NULL,
    id       TEXT NOT NULL,
    from_me  INTEGER NOT NULL,
    UNIQUE (chat, id, from_me)
);

CREATE VIRTUAL TABLE messages_fts USING fts5(body, tokenize = 'unicode61 remove_diacritics 2');

CREATE TRIGGER messages_fts_insert AFTER INSERT ON messages BEGIN
    INSERT OR IGNORE INTO message_rowids (rid, chat, id, from_me) VALUES (
        COALESCE((SELECT MAX(rid) + 1 FROM message_rowids
                  WHERE rid >= new.ts * 1000 AND rid < new.ts * 1000 + 1000), new.ts * 1000),
        new.chat, new.id, new.from_me);
    INSERT INTO messages_fts (rowid, body)
        SELECT r.rid, COALESCE(e.body, new.body) FROM message_rowids r
        LEFT JOIN message_edits e ON e.chat = new.chat AND e.id = new.id
        WHERE r.chat = new.chat AND r.id = new.id AND r.from_me = new.from_me
          AND COALESCE(e.body, new.body) IS NOT NULL;
END;

CREATE TRIGGER messages_fts_delete AFTER DELETE ON messages BEGIN
    DELETE FROM messages_fts WHERE rowid IN
        (SELECT rid FROM message_rowids WHERE chat = old.chat AND id = old.id AND from_me = old.from_me);
    DELETE FROM message_rowids WHERE chat = old.chat AND id = old.id AND from_me = old.from_me;
END;

-- Apagada para todos (body vira NULL) ou outra troca de texto.
CREATE TRIGGER messages_fts_update AFTER UPDATE OF body ON messages BEGIN
    DELETE FROM messages_fts WHERE rowid IN
        (SELECT rid FROM message_rowids WHERE chat = old.chat AND id = old.id AND from_me = old.from_me);
    INSERT INTO messages_fts (rowid, body)
        SELECT r.rid, COALESCE(e.body, new.body) FROM message_rowids r
        LEFT JOIN message_edits e ON e.chat = new.chat AND e.id = new.id
        WHERE r.chat = new.chat AND r.id = new.id AND r.from_me = new.from_me
          AND new.body IS NOT NULL;
END;

-- Edição: o índice passa a ter o texto novo; sem a edição, volta o original.
CREATE TRIGGER edits_fts_upsert AFTER UPDATE ON message_edits BEGIN
    DELETE FROM messages_fts WHERE rowid IN (SELECT rid FROM message_rowids WHERE chat = new.chat AND id = new.id);
    INSERT INTO messages_fts (rowid, body)
        SELECT r.rid, new.body FROM message_rowids r JOIN messages m
          ON m.chat = r.chat AND m.id = r.id AND m.from_me = r.from_me
        WHERE r.chat = new.chat AND r.id = new.id AND m.body IS NOT NULL AND new.body <> '';
END;

CREATE TRIGGER edits_fts_delete AFTER DELETE ON message_edits BEGIN
    DELETE FROM messages_fts WHERE rowid IN (SELECT rid FROM message_rowids WHERE chat = old.chat AND id = old.id);
    INSERT INTO messages_fts (rowid, body)
        SELECT r.rid, m.body FROM message_rowids r JOIN messages m
          ON m.chat = r.chat AND m.id = r.id AND m.from_me = r.from_me
        WHERE r.chat = old.chat AND r.id = old.id AND m.body IS NOT NULL;
END;

-- O que já existe entra no índice.
INSERT INTO message_rowids (rid, chat, id, from_me)
    SELECT ts * 1000 + ROW_NUMBER() OVER (PARTITION BY ts ORDER BY chat, id, from_me) - 1, chat, id, from_me
    FROM messages;
INSERT INTO messages_fts (rowid, body)
    SELECT r.rid, COALESCE(e.body, m.body) FROM message_rowids r
    JOIN messages m ON m.chat = r.chat AND m.id = r.id AND m.from_me = r.from_me
    LEFT JOIN message_edits e ON e.chat = m.chat AND e.id = m.id
    WHERE COALESCE(e.body, m.body) IS NOT NULL;
