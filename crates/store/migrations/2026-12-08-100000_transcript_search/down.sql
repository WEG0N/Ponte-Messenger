DROP TRIGGER messages_fts_update;
CREATE TRIGGER messages_fts_update AFTER UPDATE OF body ON messages BEGIN
    DELETE FROM messages_fts WHERE rowid IN
        (SELECT rid FROM message_rowids WHERE chat = old.chat AND id = old.id AND from_me = old.from_me);
    INSERT INTO messages_fts (rowid, body)
        SELECT r.rid, COALESCE(e.body, new.body) FROM message_rowids r
        LEFT JOIN message_edits e ON e.chat = new.chat AND e.id = new.id
        WHERE r.chat = new.chat AND r.id = new.id AND r.from_me = new.from_me
          AND new.body IS NOT NULL;
END;
DROP TRIGGER transcripts_fts_delete;
DROP TRIGGER transcripts_fts_insert;
DELETE FROM messages_fts WHERE rowid IN
    (SELECT r.rid FROM transcripts t
     JOIN message_rowids r ON r.chat = t.chat AND r.id = t.id
     JOIN messages m ON m.chat = r.chat AND m.id = r.id AND m.from_me = r.from_me
     WHERE m.body IS NULL);
