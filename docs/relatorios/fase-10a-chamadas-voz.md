# Fase 10a — Chamadas de voz 1:1: relatório

**Data:** 25/11/2026 · **Situação:** chamada de voz 1:1 implementada de ponta a ponta e conferida com o motor
simulado e com testes do áudio no Windows.

A chamada com um número real fica para a Fase 15 (ADR 0009). É lá que se valida a interoperabilidade com o app oficial,
o MOS e os 30 minutos sem queda. Vídeo, grupo, tela e links de chamada são as próximas etapas desta fase (10b em
diante).

## O que funciona

- **Ligar (J02).** O botão de telefone no topo de uma conversa 1:1 liga para a pessoa.
  - A janela de chamada mostra "Chamando…", depois "Conectando…" e, com o áudio fluindo, o cronômetro.
  - Ninguém atende em 60 s: a chamada desiste sozinha, como no app oficial.
- **Receber (J01).** Uma chamada recebida aparece de dois jeitos:
  - **na janela:** com Atender e Recusar;
  - **como aviso do Windows:** do tipo "chamada recebida", com o toque de chamada em repetição e os mesmos botões.
    Funciona com o app só na bandeja: atender pelo aviso abre a janela.
  - Se quem ligou desiste, ou se a chamada é atendida ou recusada em outro aparelho desta conta, o aviso some e a janela
    mostra o motivo.
- **Durante a chamada (J05).** Mudo (o outro lado é avisado pela biblioteca) e desligar.
- **Uma chamada por vez.** Uma segunda chamada que chega no meio de outra não toca aqui; o celular continua tocando.
- **Vídeo e grupo.** Essas chamadas recebidas avisam e podem ser recusadas, com o aviso "atenda pelo celular por
  enquanto". Atendê-las aqui vem nas próximas etapas.
- **Histórico (J08).** Nova aba "Chamadas" na barra de ícones, com perdidas em vermelho, recebidas, feitas, duração e
  "ligar de novo". Cada chamada é atualizada ao longo do caminho: tocando, depois atendida, depois a duração final.
  Vale a versão mais recente, e num empate ganha a mais "final" (teste).

## Áudio (novo crate `ponte-audio`)

Implementa os ADRs 0005 e 0006:

- **Captura e reprodução.** Pelo cpal (WASAPI), no microfone e no alto-falante padrão do Windows, numa thread de áudio
  própria com prioridade MMCSS "Pro Audio".
- **Reamostragem.** Em fluxo, entre a taxa do dispositivo e os 16 kHz da chamada, com filtro anti-aliasing (testes:
  tamanho, tom preservado e sem estalos entre blocos).
- **Cancelamento de eco.** É o Voice Capture DSP do Windows em modo filtro, em fluxo (quadros de 10 ms), com o mesmo
  código medido no spike S3.
  - O teste com eco simulado roda no DSP real do Windows e remove mais de 15 dB.
  - NS e AGC ficam desligados, para não mudar a voz.
- **Estimador de atraso por correlação.** Calcula, em sinais a 4 kHz, o atraso entre o que tocou e o eco no microfone,
  até 400 ms (o Bluetooth chega a 250 ms). Ele só aceita a medida quando o pico se destaca. Teste: acha 30, 120 e
  250 ms com voz local por cima, e não inventa um atraso sem eco (fone de ouvido) ou com a referência em silêncio.
- **Quadros da biblioteca.** Saem quadros de 60 ms (960 amostras) para a biblioteca, que codifica em **Opus**
  (`audio_opus`), como o ADR 0006 manda enquanto o MLow não é validado no Windows.
- **Fila do alto-falante limitada a 200 ms,** para não acumular atraso.

## Motor

- **Biblioteca.** A pilha `voip` (sinalização, relay, SRTP, Opus e MLow) foi ligada no projeto. Nenhum pacote novo foi
  baixado: eles já estavam no cache desde o spike S1.
- **Eventos que viram chamadas:**
  - oferta → chamada recebida;
  - desistência de quem ligou;
  - recusa;
  - chamada perdida (oferta repetida ao reconectar);
  - atendida ou recusada em outro aparelho.
- **Falhas de conexão.** Uma falha de relay ou de mídia encerra a chamada com "A chamada caiu", em vez de ficar muda.
- **Motor simulado.** Chamada recebida pelo roteiro `incoming_call`; a ligação feita é "atendida" em 1,5 s.

## Testes

- **Domínio:** resultado da chamada pelo motivo do fim (inclusive "em outro aparelho") e os motivos do servidor.
- **Banco:** a versão mais recente de cada chamada vence, num empate ganha a mais final, e a lista vem ordenada com
  nomes.
- **Áudio:**
  - reamostragem 48 → 16 kHz e 16 → 44,1 kHz;
  - estimador de atraso com eco tipo Bluetooth, e sem eco;
  - **cancelamento de eco no DSP real do Windows.**
- **Motor simulado:** receber, atender (e não atender duas vezes), desligar, ligar (só 1:1), mudo, histórico.
- **Aviso:** XML da chamada com o texto escapado, atender e recusar pelo aviso, e ids de chamada inválidos recusados.
- **Interface:** duração, estados e histórico.

## Limites conhecidos

- **Sem conta real ainda.** Interoperabilidade com o app oficial, MOS, 30 minutos sem queda e eco com o alto-falante do
  notebook ficam para a campanha da Fase 15, como planejado.
- **Dispositivo fixo.** A chamada usa o microfone e o alto-falante padrão; trocar durante a chamada (J05) vem depois.
- **Áudio não ouvido aqui.** O teste com microfone e alto-falante de verdade não foi rodado, para não usar o microfone
  sem você por perto. O cancelamento de eco foi testado com sinais simulados no DSP real.
- **Histórico só deste computador.** Sincronizar o histórico de chamadas do celular (`CallLogHistory`) vem depois.
- **Próximas etapas:**
  - vídeo 1:1 (J03, Media Foundation H.264);
  - grupo (J04);
  - compartilhar tela (J06);
  - links de chamada e sala de espera (J07);
  - reações e mão levantada (J10).
