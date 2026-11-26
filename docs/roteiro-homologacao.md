# Roteiro da homologação (Fase 15)

Testes com conta real, feitos com o usuário presente (ADR 0009).

## Montagem

| Papel | Conta | Onde |
|---|---|---|
| **Conta do Ponte** | O número de teste dedicado | Celular de teste (aparelho principal) + o Ponte vinculado como computador |
| **Contato do outro lado** | A conta pessoal do usuário | Só o celular pessoal, usado como uma pessoa qualquer que conversa com o número de teste |

- **O Ponte nunca se vincula à conta pessoal**, nem lê nada dela; ela só conversa com o número de teste.
- **Grupos de teste:** criados pelo número de teste, com a conta pessoal como membro. Para grupos com 3 ou mais pessoas,
  basta a conta pessoal e o próprio número de teste. Nada de grupos de terceiros.
- **Cuidados contra restrição da conta (ADR 0011):** ritmo de uso normal, sem rajadas de mensagens nem entrada em
  muitos grupos.

## Antes de começar

1. Instalar a versão de teste pelo instalador (`tools/release.ps1`) num perfil limpo.
2. Ter o celular de teste carregado e com o WhatsApp atualizado.
3. Ter à mão a planilha de resultados (uma linha por item da matriz: ok, falha ou observação).

## Roteiro

Cada passo diz quem faz e o que conferir. **T** é o número de teste (no Ponte ou no celular de teste) e **P** é a conta
pessoal.

### 1. Vinculação e sessão (A01–A07)

- Vincular por QR; desvincular pelo celular; vincular por código de telefone.
- Fechar e abrir o app: a sessão continua.
- Tirar a internet por 1 minuto e voltar: reconecta sozinho.

### 2. Conversas e mensagens (B, C)

- **P → T:** texto, emoji, mensagem longa, link, resposta, menção em grupo. Conferir que chega no Ponte, com aviso do
  Windows e contagem.
- **T (Ponte) → P:** texto, resposta, encaminhar, editar (até 15 min), apagar para todos, reação, enquete, mensagem
  temporária.
- Recibos: entregue e lida nos dois sentidos, com a confirmação de leitura ligada e desligada (K04).
- Fixar, arquivar, silenciar, marcar como não lida e limpar. Conferir no celular de teste.
- Buscar por texto antigo.

### 3. Mídia (D)

- **P → T:** foto, vídeo, documento, figurinha, mensagem de voz. Abrir, salvar e transcrever a voz.
- **T → P:** foto colada, arrastar arquivo, documento grande (perto de 100 MB), mensagem de voz gravada no Ponte.

### 4. Grupos, comunidades, canais e status (F, G, H, I)

- Criar grupo com P; mudar nome, foto e descrição; promover e remover; link de convite; pedir para entrar com aprovação.
- Comunidade com o grupo; seguir um canal público pelo link; publicar e ver status entre T e P.

### 5. Chamadas (J)

- **Voz 1:1:** P liga para T (atender pelo aviso do Windows e pela janela); T liga para P. Mudo e desligar, nos dois
  sentidos.
- **Vídeo 1:1:** câmera ligada e desligada no meio; pedido de vídeo durante uma chamada de voz.
- **Grupo:** chamada no grupo de teste, com reações, mão levantada e compartilhar a tela; link de chamada com sala de
  espera.
- **Eco:** com alto-falante e microfone do notebook, P não deve ouvir a própria voz.
- **Histórico:** chamadas feitas pelo celular de teste aparecem no Ponte.

### 6. Privacidade, perfil e app (K, L)

- Mudar o visto por último, a foto e o recado no Ponte; conferir no celular de teste e no que P vê.
- Bloquear e desbloquear P.
- Trocar nome, recado e foto do perfil.
- **Bloqueio do app:** Windows Hello e senha; a mídia não aparece com o app travado.
- **Microfone, câmera e tela de verdade:** os testes manuais (`cargo test -- --ignored`).
- **Narrador do Windows:** percorrer a lista de conversas e a janela de chamada.

### 7. Atualização

- Instalar a versão N−1 e publicar a N num repositório de teste. O aviso aparece, e "Atualizar e reiniciar" termina na
  versão N, com a sessão intacta.

## Depois

Cada falha vira uma tarefa da Fase 16, e cada linha da matriz recebe o resultado e a data.
