-- Rodada 0.1.11: conversas que avisam mesmo com o Não perturbe ligado (M08). Ficam aqui, no banco cifrado, e não
-- no preferences.json, porque o id de uma conversa individual é o número de telefone.
CREATE TABLE dnd_exceptions (
    chat TEXT PRIMARY KEY NOT NULL
);
