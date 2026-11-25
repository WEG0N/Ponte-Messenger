-- Fase 5: envio de mensagens.

-- Estado de entrega das mensagens enviadas por esta conta. Tabela à parte porque um recibo pode chegar antes da
-- própria mensagem (histórico fora de ordem): o estado fica guardado e aparece quando a mensagem chega.
CREATE TABLE message_status (
    chat       TEXT NOT NULL,
    id         TEXT NOT NULL,
    -- 1 pendente, 2 enviada, 3 entregue, 4 lida, 5 reproduzida. Só aumenta.
    status     INTEGER NOT NULL DEFAULT 0,
    failed     INTEGER NOT NULL DEFAULT 0,
    failed_at  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;

-- Fila de saída: sobrevive a quedas e reinícios. O id da mensagem é gerado antes do primeiro envio e reaproveitado
-- em cada nova tentativa, então reenviar nunca duplica. A linha sai quando o servidor confirma.
CREATE TABLE outbox (
    chat        TEXT NOT NULL,
    id          TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    attempts    INTEGER NOT NULL DEFAULT 0,
    next_at     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;

CREATE INDEX outbox_due ON outbox (next_at, created_at);

-- Rascunho por conversa (B11): só local.
CREATE TABLE drafts (
    chat        TEXT PRIMARY KEY NOT NULL,
    body        TEXT NOT NULL,
    updated_at  INTEGER NOT NULL
);
