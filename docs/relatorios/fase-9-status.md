# Fase 9 — Status e recursos adicionais: relatório

**Data:** 25/11/2026 · **Situação:** Status e recursos adicionais implementados e conferidos com o motor simulado. A
transcrição de voz (D08) roda localmente, desligada até o usuário ativar. A validação com status
reais fica para a Fase 15. O plano original está em `fase-9-plano.md`.

## Correção

As mensagens de status (`status@broadcast`) entrariam como uma conversa "Contato sem nome". Agora elas ficam fora da
lista de conversas, das não lidas, dos avisos do Windows e da busca (teste).

## O que funciona

- **Aba Status (I01).** Fica na barra de ícones, entre Conversas e Contatos, e mostra só as últimas 24 horas:
  - "Meu status", com atalhos para status de texto e para foto ou vídeo;
  - **Recentes**, com o anel destacado enquanto há algo não visto;
  - **Vistos** e **Silenciados** (recolhíveis).
- **Visualizador (I02).** Barras de progresso por status, avanço automático e pausa (espaço ou botão). Para navegar,
  clique à esquerda ou à direita, ou use as setas; Esc fecha. Ao acabar os status de uma pessoa, passa para a próxima
  com status não visto, como no app oficial.
  - O status de texto aparece com a cor de fundo e a fonte de quem postou.
  - Foto e vídeo vêm do servidor, cifrados no disco; enquanto carrega, aparece a miniatura borrada.
- **Visto (I03).** Abrir um status manda o "visto" para quem postou e marca como visto aqui. Um status visto no
  celular também fica marcado aqui.
- **Responder e reagir (I04).** A resposta vai para a conversa com quem postou, citando o status: lá aparece
  "Contato · Status", e o app de quem recebe mostra o status citado. Há seis reações rápidas.
- **Publicar (I05).**
  - Texto com oito cores próprias do Ponte e cinco fontes, até 700 caracteres.
  - Foto ou vídeo com legenda, escolhidos pelo seletor do Windows.
- **Privacidade (I06).** Quem recebe é calculado no núcleo, pela privacidade que o celular sincronizou: meus contatos,
  meus contatos exceto, ou só com. A aba mostra quem vê seus status, e mudar isso é no celular.
  - **Privacidade desconhecida:** o app não publica e explica o motivo. Esse é o caso de quando o celular ainda não
    sincronizou, ou quando usa amigos próximos ou uma lista. Nunca se supõe "todos os contatos", como a biblioteca
    recomenda.
- **Quem viu (I07).** "Visto por N", com os nomes, nos meus status.
- **Silenciar (I08).** Por pessoa, sincronizado com o celular pelo app-state; um silenciamento feito no celular
  também chega aqui.
- **Apagar meu status.** Some para todos que o receberam. O app guarda para quem cada status foi enviado, porque apagar
  precisa da mesma lista.
- **Aviso de status novo (I09).** O app oficial no Windows não avisa, e o Ponte também não.

## Outros recursos (N01–N05)

| Item | Situação |
|---|---|
| N01 — Meta AI | A conversa aparece como conversa comum; os recursos próprios da Meta AI são do celular. |
| N02 — Business | Etiquetas e respostas rápidas só existem em conta Business; ficam para quando houver uma conta Business de teste. |
| N03 — Listas de transmissão | O desktop oficial não cria listas; as mensagens de lista chegam como conversa direta, o que já funciona. |
| N04 — Avatares | Criar avatar é só no celular; as figurinhas de avatar aparecem como figurinhas. |
| N05 — Interoperabilidade (UE) | Só no celular. |

## Proteção da conta

- **Status publicados:** no máximo 30 por dia.
- **Destinatários:** só os que a privacidade do próprio usuário define.

## Testes

- **Domínio:** destinatários por privacidade (nunca "todos" sem privacidade conhecida, exceto, só com, ninguém) e o
  texto da privacidade.
- **Banco:**
  - status fora das conversas e da busca;
  - agrupamento por pessoa nas 24 h, do mais antigo para o mais novo;
  - visto e silenciado (o mais recente vence), aparência, e o apagado por quem postou some;
  - "Visto por" e para quem foi enviado;
  - a resposta a um status sai da fila de saída citando o status.
- **Convergência:** os fatos de status (visto, silenciado, aparência) entraram no teste de propriedade, com a conversa
  `status@broadcast` junto com as demais.
- **Adaptador:** "visto" em outro aparelho, quem viu um status meu e a cor e fonte do status de texto.
- **Motor simulado:** publicar, quem viu, silenciar e apagar; recusa sem destinatários.
- **Interface:** cores, durações (texto longo e vídeo), separação da lista e onde o visualizador começa.

## Limites conhecidos

- Status de voz (publicar) e de áudio (tocar): pendentes.
- Mudar a privacidade do status pelo Ponte: hoje só no celular.
- A confirmação de leitura do status ainda não respeita a opção "confirmações de leitura" desligada, porque essa
  configuração chega na Fase 11.
- Um status meu publicado em outro aparelho é apagado para a privacidade atual, a melhor aproximação da lista do envio.

## Transcrição de voz (D08)

- **Tudo neste computador.** Usa o Whisper (whisper.cpp, MIT, via `whisper-rs` 0.16, novo crate
  `ponte-transcribe`), e o áudio nunca sai do computador.
- **Desligada até o usuário ativar.** Em Configurações → Mensagens de voz → Ativar, o modelo oficial "base"
  (141 MB) é baixado do repositório do whisper.cpp no Hugging Face, com barra de progresso e opção de cancelar.
  - O arquivo é conferido por tamanho e SHA-256 (o SHA-1 confere com a lista oficial); se não conferir, é apagado.
  - "Desativar" apaga o modelo.
- **Uso.** Mensagens de voz e de áudio ganham "Transcrever". O texto fica guardado no banco cifrado, embaixo do áudio,
  e some quando a mensagem é apagada, para mim ou para todos.
- **Memória.** O modelo só fica na memória durante a transcrição (zero de RAM extra quando desligada ou parada), e
  uma transcrição roda de cada vez.
- **Medição.** Uma fala de 10 s em português, gerada pela voz do Windows e passada pelo caminho completo de mensagem
  de voz (OGG/Opus → PCM 16 kHz → Whisper), foi transcrita em **4,3 s**, com o idioma detectado sozinho:
  > Olá! Esta é uma mensagem de teste do Pontimescender. Amanhã a gente se encontra às três horas.

  Só o nome do app saiu errado.
- **Processador.** É preciso AVX2 (processadores desde 2013). Sem ele, o app explica que não dá para transcrever, em
  vez de travar.

### Correções de build encontradas

- **Código C/C++ sem otimização.** O crate `cmake` troca as flags padrão do MSVC por outras sem `/O2`, então o código
  C/C++ era compilado sem otimização: a transcrição levava 35 s. Com as flags de otimização definidas em
  `.cargo/config.toml`, caiu para 4,3 s. A libopus das mensagens de voz também passou a sair otimizada.
- **libclang.** As definições em Rust do whisper.cpp que vêm no pacote foram geradas para Linux e não servem no
  Windows. Elas agora são geradas na compilação com o libclang portátil: o pacote `libclang` 18.1.1 do PyPI, com
  licença Apache-2.0 do LLVM, fica extraído em `tools/libclang` (fora do Git) e só é usado para compilar.

### Testes

- **Decodificação:** mensagem de voz OGG/Opus para PCM 16 kHz mono, com o pre-skip; o que não é voz é recusado.
- **Banco:** a transcrição aparece na mensagem, some ao apagar para todos (e não volta) e ao apagar para mim.
- **Testes manuais** (`--ignored`, precisam de rede ou do modelo): a transcrição real da fala acima e o download pelo
  app, com conferência do SHA-256.
