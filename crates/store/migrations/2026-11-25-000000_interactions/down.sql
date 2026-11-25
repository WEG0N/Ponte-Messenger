DROP TABLE message_stars;
DROP TABLE message_tombstones;
DROP TABLE message_revokes;
DROP TABLE message_edits;
DROP TABLE reactions;
ALTER TABLE messages DROP COLUMN quoted_preview;
ALTER TABLE messages DROP COLUMN quoted_from_me;
ALTER TABLE messages DROP COLUMN quoted_sender;
ALTER TABLE messages DROP COLUMN quoted_id;
