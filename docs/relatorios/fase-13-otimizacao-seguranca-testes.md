# Fase 13 — Otimização, segurança e testes: relatório

**Data:** 26/11/2026 · **Situação:** revisão de segurança, testes com entradas aleatórias, otimização da abertura e
roteiro de longa duração com recuperação de falhas, todos feitos.

A rodada de **7 dias** que a análise pede usa o mesmo roteiro (`tools/soak.ps1 -Minutes 10080`). Ela fica para quando
o computador puder ficar uma semana ligado. Nesta sessão rodou a versão curta (resultado abaixo).

## Segurança

- **Revisão.**
  - **CSP:** só o próprio app; estilos em linha são a única exceção.
  - **Permissões da janela:** mínimas — os comandos do app e os botões da barra de título.
  - **Protocolo `media://`:**
    - nomes de arquivo só hexadecimais, até 64 caracteres, sem travessia de caminho;
    - faixas (`Range`) validadas;
    - travado quando o app está bloqueado.
  - **Avisos do Windows:** XML escapado (teste da Fase 7).
  - **Logs:** passam por redação (Fase 2). A senha do bloqueio fica só em hash Argon2id (Fase 11b).
- **Achado e corrigido: links externos.**
  - **Problema:** os links do "Sobre" (licenças e código-fonte) usavam `target="_blank"`. Dentro da janela do app, isso
    é bloqueado ou carrega o site no próprio app.
  - **Navegação travada:** a janela agora só carrega o próprio app (`on_navigation`). Qualquer outro endereço é
    recusado e registrado.
  - **Links externos:** abrem no navegador padrão do Windows por um comando que aceita só `https://` bem formado, sem
    usuário e senha, espaços ou caracteres de controle, até 2048 caracteres.
- **Não há achados altos em aberto.**

## Testes com entradas aleatórias (parsers)

Ficou no lugar do `cargo-fuzz`, que exige o Rust nightly. São testes de propriedade (proptest, já no projeto), com
4 mil entradas aleatórias por teste, a cada execução da suíte:

| Parser | O que se confere |
|---|---|
| Separador e reparo de H.264 Annex-B (vídeo vindo da rede) | Nunca entra em pânico; o reparo só acrescenta bytes |
| Cabeçalho `Range` do protocolo de mídia | Nunca entra em pânico; a faixa aceita fica dentro do arquivo |
| Argumentos dos avisos do Windows (vêm de fora do app) | Nunca entram em pânico |
| Nomes de arquivo de mídia | O que é aceito não tem `.`, `/`, `\` nem `:` |
| Endereços externos | O que é aceito é sempre `https` |
| Links de chamada | Token aceito sempre curto e com caracteres seguros |
| JIDs | Nunca entram em pânico; o aceito tem `@` |
| Registro do histórico de chamadas do celular | Nunca entra em pânico com números extremos |

Nenhum achado.

## Desempenho

| Métrica | Meta | Antes | Agora |
|---|---|---|---|
| Abertura (1ª pintura, 5 medidas, máquina parada) | ≤ 1,5 s | mediana 1,32 s (1,26–1,56) | **mediana 1,0 s (0,97–1,03)** |
| Pacote inicial da interface | — | 609 KB | **489 KB** |
| Memória com a janela aberta | ≤ 180 MB (orçamento do teste: 130 MB) | 83–86 MB | 83–86 MB |

- **O que mudou na abertura:** as telas que não aparecem nela passaram a carregar só quando abertas. São
  Configurações (com a lista de licenças), Status, Chamadas, Comunidades e Contatos, que somam 120 KB.
- **Memória na bandeja com o motor conectado:** medida pela longa duração (abaixo).

## Longa duração e recuperação de falhas

- **Motor simulado.** Novo passo `Soak` e roteiro `soak`: mensagens fictícias sem parar (uma a cada 500 ms, em 40
  conversas) e uma queda com reconexão a cada 200 mensagens.
  - **Teste automático:** mais de 200 mensagens, com quedas, e nenhuma duplicada.
- **`tools/soak.ps1`** roda o app de verdade com esse roteiro, só na bandeja ou com a janela (`-Window`), e:
  - mede a memória e a CPU da árvore de processos;
  - a cada `-CrashEveryMin` minutos, **mata o app à força** no meio do tráfego e reabre sobre os mesmos dados,
    conferindo que o banco cifrado abre;
  - falha se a memória crescer mais que `-MaxGrowthMB` dentro de uma rodada.

  Os avisos do Windows ficam desligados no diretório de teste, para não encher a tela.

**Rodada curta desta sessão** (20 minutos, só na bandeja, duas mensagens por segundo, falha forçada a cada 5 minutos):

| Medida | Resultado |
|---|---|
| Memória privada na bandeja, com o motor conectado e recebendo | **9,7–10,6 MB** (meta: ≤ 40 MB) |
| Crescimento na rodada mais longa | **0,3 MB** (limite do teste: 25 MB) |
| Falhas forçadas (app morto no meio do tráfego) | 3 |
| Reaberturas com o banco íntegro | **3 de 3**, abrindo em 0,85–0,91 s |

Veredito: **aprovada**. A rodada de 7 dias, com a janela aberta numa parte do tempo, fica para a Fase 16.

## Para manter

- **Rodada de 7 dias:** `powershell -File tools\soak.ps1 -Exe target\release\ponte.exe -Minutes 10080 -CrashEveryMin 360`.
- **Parser novo que lê dados de fora:** ganha um teste de propriedade como os acima.
