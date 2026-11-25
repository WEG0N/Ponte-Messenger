-- Fase 6: mídia. A descrição (com a chave de mídia) fica no banco cifrado; o arquivo baixado fica em media/,
-- cifrado com chave própria (ponte-security::media_file).
CREATE TABLE media (
    chat         TEXT NOT NULL,
    id           TEXT NOT NULL,
    kind         TEXT NOT NULL,
    direct_path  TEXT NOT NULL,
    media_key    BLOB NOT NULL,
    enc_sha      BLOB NOT NULL,
    sha          BLOB NOT NULL,
    length       INTEGER NOT NULL,
    mimetype     TEXT,
    file_name    TEXT,
    width        INTEGER,
    height       INTEGER,
    duration     INTEGER,
    thumb        BLOB,
    waveform     BLOB,
    -- Nome do arquivo baixado em media/ (NULL = ainda não baixado).
    local_file   TEXT,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;

CREATE INDEX media_by_file ON media (local_file);

-- Arquivos de mídias apagadas, à espera de serem removidos do disco pelo app.
CREATE TABLE media_trash (
    file TEXT PRIMARY KEY NOT NULL
) WITHOUT ROWID;
