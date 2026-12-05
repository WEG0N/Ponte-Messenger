-- Rodada 0.1.11: quantas vezes a mensagem já foi encaminhada (C05). 5 ou mais: "Encaminhada com frequência";
-- ao encaminhar de novo, a nova vai com a contagem + 1, como o app oficial.
ALTER TABLE message_forwarded ADD COLUMN score INTEGER NOT NULL DEFAULT 1;
