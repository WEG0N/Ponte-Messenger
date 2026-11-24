# S2 — Vincular conta de homologação e trocar mensagens no Windows

**Resultado: ⏸ ADIADO PARA A CAMPANHA FINAL (Fase 15, [ADR 0009](../../docs/adr/0009-validacao-com-conta-real-no-final.md)); ferramenta pronta** · 23/11/2026

## Pergunta

No Windows, com o whatsapp-rust atual (HEAD `113f86af`) e o banco de protocolo cifrado (solução do S4), conseguimos:
1. vincular por QR e por código de 8 caracteres;
2. trocar mensagens de texto com recibos de servidor, entrega e leitura, com latência aceitável;
3. receber mensagens enviadas enquanto o app estava fechado (sincronização offline), **sem perdas nem duplicatas**;
4. reconectar sozinho após queda de rede;
5. medir a RAM e a CPU do núcleo conectado (a parcela que faltou no S5)?

## Ferramenta preparada

[`spikes/s2-mensagens`](../s2-mensagens/src/main.rs), sobre a API `Bot` do whatsapp-rust:
- QR desenhado no terminal, ou código de vinculação com `--phone`.
- Banco `protocol.db` cifrado com SQLCipher; chave mestra protegida por DPAPI (`data/master-key.dpapi`).
- `--peer <número> --count N`: envia N mensagens numeradas ao celular de teste e mede ack do servidor, entrega e leitura (p50/p95).
- Responde "pong" (citando) quando o celular de teste envia `ponte:ping`.
- Grava os IDs recebidos em `data/seen-ids.txt` para detectar **duplicatas entre reinícios**.
- Métricas em `data/metrics.jsonl` **sem conteúdo de mensagens e sem números** (só um hash curto do remetente).

Ela também serve de cliente para o S3c, e o `voip-cli` da biblioteca pode usar a mesma conta vinculada.

## Roteiro de execução (≈ 30 min, com os dois números)

Conta A = número dedicado vinculado ao Ponte · Conta B = número dedicado no celular de teste.

| # | Passo | Critério de aprovação |
|---|---|---|
| 1 | Rodar `s2-mensagens`, escanear o QR com o celular da **conta A** | Vincula; o evento `connected` é registrado |
| 2 | Desvincular e vincular de novo com `--phone <A>` (código de 8 caracteres) | Vincula pelo código |
| 3 | `--peer <B> --count 50` | 50/50 com ack; 50/50 entregues; p95 de entrega < 2 s |
| 4 | No celular B, abrir a conversa | Recibos de leitura registrados |
| 5 | No celular B, enviar `ponte:ping` 10 vezes | 10 pongs citando a mensagem |
| 6 | Fechar o app; do celular B, enviar 20 mensagens; reabrir | 20 recebidas marcadas como offline; **0 duplicatas** |
| 7 | Com o app conectado, desligar o Wi-Fi por 2 min e religar | Reconecta sozinho em < 10 s; nada perdido |
| 8 | `measure-tree.ps1` durante 10 min conectado e ocioso | RAM e CPU do núcleo registradas (meta: ≤ 60 MB somando o S5) |
| 9 | Reiniciar o app 3 vezes | Não pede QR de novo; a sessão sobrevive |
| 10 | Remover o dispositivo pelo celular A | Evento `logged_out` recebido |

## Pré-requisitos

- Dois números dedicados (você vai providenciar).
- Uma condição de ambiente descoberta no S4: **compilar com o diretório de saída num caminho só ASCII**,
  porque o `openssl-sys` falha com "<nome com acento>" no caminho:
  ```powershell
  $env:CARGO_TARGET_DIR = 'C:\Users\<NOME~1>\Desktop\ponte\target'
  ```

## Estado do build

Compila no Windows sem avisos (`target/release/s2-mensagens.exe`). Ainda **não foi executada**: executar inicia uma
vinculação real com os servidores do WhatsApp, o que só deve acontecer com o número de homologação.

## Conclusão

A ferramenta está pronta. O portão do S2 só pode ser declarado depois da execução com as contas reais.
