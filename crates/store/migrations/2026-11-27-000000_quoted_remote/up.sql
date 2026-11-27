-- Fase 14b (C04): resposta em particular. A citada é de outra conversa (o grupo de onde veio a mensagem).
ALTER TABLE messages ADD COLUMN quoted_remote TEXT;
