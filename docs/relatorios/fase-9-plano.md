# Fase 9 — Status e recursos adicionais: plano

**Data:** 25/11/2026. Escopo do roteiro: I01–I09 (Status), N01–N05 (outros recursos) e D08 (transcrição de voz).
Comunidades (G01–G06) e canais (H01–H06), previstos na Fase 8, vêm logo depois desta fase.

## Correção: status fora da lista de conversas

Hoje as mensagens de status (`status@broadcast`) entrariam como uma conversa. Elas saem da lista de conversas, das não
lidas, dos avisos e da busca.

## Status (I01–I09)

- **Guardar.** Os status ficam em `messages` (conversa `status@broadcast`, autor = quem postou). As tabelas novas são:
  - `status_views`: status já vistos aqui ou no celular;
  - `status_mutes`: silenciados, com o mais recente vencendo, sincronizado pelo app-state `UserStatusMuteUpdate`;
  - `status_style`: cor de fundo e fonte do status de texto;
  - `status_sent`: para quem cada status meu foi enviado, para poder apagá-lo.
- **Ver (I01) e reproduzir (I02).** Uma aba "Status" na barra de ícones, como no app oficial:
  - a lista separa meu status, recentes, vistos e silenciados, só das últimas 24 h;
  - o visualizador tem barras de progresso, avança sozinho, pausa e vai para o anterior ou o próximo;
  - imagem, vídeo e áudio vêm pelo `media://`.
- **Visto (I03).** Abrir um status manda a confirmação de leitura e marca como visto.
- **Responder e reagir (I04).** A resposta vai para a conversa com quem postou, citando o status (`remote_jid =
  status@broadcast`, coluna `quoted_status`). As reações rápidas vão pelo canal do status.
- **Publicar (I05).** Texto com cor de fundo, ou imagem e vídeo com legenda.
- **Privacidade (I06).** Quem recebe é calculado da privacidade sincronizada do celular: meus contatos, meus contatos
  exceto, ou só com. Se a privacidade ainda não é conhecida, o app não publica, em vez de supor "todos os contatos",
  como a biblioteca recomenda. A privacidade é mostrada aqui e mudada no celular.
- **Quem viu (I07).** Os recibos dos meus status, por pessoa.
- **Silenciar (I08)** por contato, sincronizado com o celular.
- **Aviso de status novo (I09).** O app oficial no Windows não avisa; o Ponte também não.
- **Apagar o meu status.** Com a mesma lista de quem o recebeu.

## Outros recursos (N01–N05)

Estes itens são documentados, e a interface só exibe o que existe:

- **N01, Meta AI:** aparece como conversa comum, se vier.
- **N02, recursos Business:** etiquetas e respostas rápidas só em conta Business, para conferir na campanha.
- **N03, listas de transmissão:** só no celular.
- **N04, avatares:** só no celular; as figurinhas de avatar já aparecem como figurinhas.
- **N05, interoperabilidade:** só no celular.

## Transcrição de voz (D08)

Whisper local, com o modelo baixado sob demanda. Precisa de uma dependência nova e de baixar o modelo, então pede
aprovação antes.
