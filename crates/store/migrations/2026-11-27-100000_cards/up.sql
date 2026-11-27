-- Fase 14b (C24, C25): cartão da mensagem — contato compartilhado (vCard já lido) ou localização — em JSON.
CREATE TABLE message_cards (
    chat  TEXT NOT NULL,
    id    TEXT NOT NULL,
    card  TEXT NOT NULL,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
