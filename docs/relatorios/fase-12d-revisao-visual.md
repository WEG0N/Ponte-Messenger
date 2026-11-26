# Fase 12d — Revisão visual: relatório

**Data:** 26/11/2026 · **Situação:** revisão feita com o motor simulado (dados fictícios). Os problemas achados foram
corrigidos.

## Como foi feita

O app abriu com o motor simulado nos temas claro e escuro, em janela larga (1180×760) e estreita (820×640). A
navegação foi pelos atalhos de teclado, sem mexer no mouse, e as capturas foram só da janela do Ponte, e só com ela em
primeiro plano.

Telas revistas:

- conversa aberta;
- Chamadas (com os links de chamada);
- Status;
- Comunidades;
- Contatos;
- Configurações (perfil, aparência, tamanho e idioma);
- lista de atalhos.

## O que estava bom

- **Temas.** Contraste e hierarquia nos dois, inclusive nos componentes novos (perfil, privacidade, atalhos, painel de
  links).
- **Janela estreita.** Lista e conversa continuam usáveis; as mensagens quebram linha sem cortar.
- **Estados vazios** com texto de orientação (Chamadas, Status).

## O que foi corrigido

1. **Ícone de chamada.**
   - **Problema:** era o desenho de um celular. Na barra lateral e no topo da conversa dava para confundir com
     "aparelhos".
   - **Agora:** é um fone de telefone. Girado, vira "desligar" na janela de chamada.
2. **Contorno duplo no foco.**
   - **Problema:** com o foco pelo teclado (por exemplo, Ctrl+F), campos que já têm anel ou borda de foco ganhavam
     também o contorno global, um retângulo dentro da caixa arredondada.
   - **Agora:** o contorno global respeita quem declara `outline-none`, porque esses elementos já têm o próprio
     indicador.
3. **Frases partidas em inglês.**
   - **Prévia do link de chamada:** virou uma frase inteira ("Video call from Ana").
   - **Data de criação do grupo:** usa "on".

## Fica para a Fase 15 (com o usuário)

- **Telas com conta real:** a vinculação e as chamadas com vídeo de verdade.
- **Leitor de tela:** conferir com o Narrador do Windows.
