-- Fase 6b: envio de mídia. Dados devolvidos pelo upload (para reenviar sem subir o arquivo de novo).
ALTER TABLE media ADD COLUMN url TEXT;
ALTER TABLE media ADD COLUMN sidecar BLOB;
ALTER TABLE media ADD COLUMN key_ts INTEGER;
