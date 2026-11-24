# S3 — Chamadas de voz no Windows (whatsapp-rust `voip` + áudio nativo + cancelamento de eco)

**Resultado: 🟨 PARCIAL.** A parte sem conta está avaliada. A chamada real aguarda os números de homologação · 23/11/2026

O S3 foi dividido em três etapas:

| Etapa | O quê | Precisa de | Situação |
|---|---|---|---|
| **S3a** | Avaliação objetiva de cancelamento de eco (sinais sintéticos) | nada | ✅ executada |
| **S3b** | `voip-cli loopback` no Windows: microfone → Opus → SRTP → alto-falante, com fone de ouvido | você + fone | ✅ executada (ver abaixo) |
| **S3c** | Chamada de voz 1:1 real (app ↔ celular de teste), 30 min, nos dois sentidos, com medição de CPU/RAM | números de homologação | ⬜ pendente |

A compilação de toda a pilha `voip` no Windows já foi feita no S1 (ver relatório S1).

**Novo risco vindo do S1:** 3 testes do codec **MLow** (o codec padrão das chamadas) falham no Windows por diferenças numéricas
de ponto flutuante. São determinísticas e provavelmente vêm da libm da plataforma. A S3c precisa confirmar se a voz sai inteligível
nos dois sentidos com MLow e, como comparação, com Opus.

---

## S3a — Cancelamento de eco

### Candidatos

| Biblioteca | Tipo | Licença | Situação |
|---|---|---|---|
| **`sonora` 0.3** | Port em Rust puro do WebRTC Audio Processing completo (AEC3, supressão de ruído, AGC2, filtro passa-alta) | BSD-3 | **Avaliado**: abafa demais na fala simultânea |
| **WebRTC APM 1.3 (C++)** | Original, empacotado no Ubuntu | BSD-3 | **Avaliado como referência** (no WSL): melhor que o `sonora` na fala simultânea |
| **Voice Capture DSP (Windows)** | Componente do sistema, modo filtro | parte do Windows | **Avaliado: recomendado**, com compensação de atraso |
| `aec3` 0.4 | Port em Rust do AEC3, com API de grafo ainda instável ("work in progress") | MIT/BSD-3 | Não avaliado (API instável) |
| `webrtc-audio-processing` 2.1 | Wrapper do C++ original do WebRTC | BSD-3 | Não avaliado: exige meson/ninja. É a **referência** para comparar com o `sonora` em S3b |

Usar Rust puro evita compilar C++ do WebRTC no MSVC, que era um risco listado na análise.

### Método

[`spikes/s3-aec`](../s3-aec/src/main.rs). Cenário de notebook com alto-falante alto: o eco chega ~6 dB abaixo da voz remota,
com resposta de sala RT60 ≈ 250 ms e atrasos de 20, 60, 120 e 250 ms (a faixa real do áudio no Windows).
Os sinais são 16 kHz mono (a taxa do PCM da pilha VoIP do whatsapp-rust), em quadros de 10 ms.
As vozes são **sintéticas** (harmônicos com envelope silábico, semente fixa), com 30 s por cenário.
O AEC recebe **atraso desconhecido** (`set_stream_delay_ms(0)`) e precisa estimar sozinho.
A saída é alinhada à fala local por correlação antes de calcular o SI-SDR.

### Resultados (`spikes/s3-aec/logs/run.md`)

| Métrica | Critério | Medido (só AEC, 4 atrasos) | Situação |
|---|---|---|---|
| Redução de eco (ERLE), só o remoto falando | ≥ 20 dB | **40,9–42,0 dB** (com NS: 52,8–54,0) | ✅ |
| Convergência | rápida | **≤ 1 s** em todos os atrasos | ✅ |
| Fala local sozinha (não pode ser cortada) | ≥ −3 dB | **−0,4 a −0,8 dB** | ✅ |
| Atraso de processamento | baixo | 7,9 ms (AEC) · 13,9 ms (AEC+NS+AGC2) | ✅ |
| CPU | < 2 % de um núcleo | **0,07–0,12 ms por quadro de 10 ms** (0,7–1,2 % de um núcleo) | ✅ |
| **Fala simultânea** (os dois falando) | fala local preservada | fala local **atenuada 11–18 dB**; SI-SDR de +5 dB (sem AEC) para −5 a −9 dB | ❌ |

Testei um ajuste mais sensível da detecção de fala local dominante (`snr_threshold` 30→10, `enr_threshold` 0,25→0,5,
detecção por sub-banda), e ele **não melhorou** o resultado.

### Repetição com fala real (`S3_SPEECH=1`, `spikes/s3-aec/logs/run-fala-real.md`)

Para descartar o efeito das vozes sintéticas, repeti com **fala gerada pelo TTS do Windows (SAPI)**, com duas vozes
diferentes: Microsoft Zira (en-US) como lado remoto e Microsoft Maria (pt-BR) como lado local, 16 kHz, mesmo roteiro.
Os arquivos ficam em `spikes/s3-aec/audio/`.

| Métrica | Sintético | **Fala real (TTS)** |
|---|---|---|
| ERLE (só AEC) | 40,9–42,0 dB | **36,4–37,6 dB** ✅ |
| Convergência | ≤ 1 s | **≤ 1 s** ✅ |
| Fala local sozinha | −0,4 a −0,8 dB | **−0,3 dB** ✅ |
| Fala local durante fala simultânea | −11 a −18 dB | **−12,9 a −15,8 dB** ❌ |
| SI-SDR na fala simultânea (sem → com AEC) | +5 → −5 a −9 dB | **+5 → −10 a −12 dB** ❌ |

CPU nesta rodada: 0,17–0,36 ms por quadro, porque havia compilação pesada em paralelo. Continua abaixo de 4 % de um núcleo.

### Interpretação

- Em eco puro, o `sonora` é excelente: remove 36–42 dB, converge em 1 s e custa menos de 1 % de CPU (sem carga paralela).
- Na fala simultânea, o supressor age quase como **meia-duplex**: abafa quem fala aqui em ~14 dB enquanto o outro lado fala.
  **O resultado se repete com fala real**, então não é artefato do sinal sintético.
- O cenário é exigente (eco só 6 dB abaixo da voz local, típico de alto-falante de notebook alto), mas esse é o caso real.
  Com fone de ouvido o problema não existe, porque não há eco.
- É o **principal risco técnico** levantado até agora: a experiência de chamada em viva-voz depende disso.

### O que falta para fechar o AEC (em S3b)

1. ~~Repetir com fala real~~ (feito com TTS; o resultado se confirmou).
2. ~~Comparar o `sonora` com o WebRTC original em C++~~ (**feito em 23/11/2026**, ver abaixo). O crate
   `webrtc-audio-processing-sys` 2.1 **não compila nativamente no Windows**: o build script chama `meson`, `ninja`, `cp` e `objcopy`
   e baixa o abseil-cpp durante o build. Por isso a comparação rodou no WSL (Ubuntu 26.04).

### Comparação com o WebRTC original em C++ (S3b-1)

- **Referência:** `libwebrtc-audio-processing-1` 1.3 (o pacote do Ubuntu, usado pelo PulseAudio/PipeWire), chamado pelo
  programa [`spikes/s3-aec/ref/aecref.cc`](../s3-aec/ref/aecref.cc). Ele roda no WSL e a ferramenta `s3-aec` o chama via `wsl.exe`
  (`S3_REF=1`).
- **Mesmos sinais, mesma configuração:** AEC3 sem NS, AGC ou HPF; atraso informado = 0; quadros de 10 ms a 16 kHz; mesmas métricas.
- **Logs:** `spikes/s3-aec/logs/run-ref-sint.md` (sinal sintético) e `run-ref-fala.md` (fala real, TTS).

**Fala real (TTS), "só AEC", 4 atrasos:**

| Métrica | `sonora` (Rust) | **WebRTC C++ (referência)** |
|---|---|---|
| ERLE, só o remoto falando | 36,4–37,6 dB | 26,4–36,8 dB |
| Convergência | ≤ 1 s | ≤ 1 s |
| Fala local sozinha | −0,3 dB | −0,2 dB |
| **Fala local durante fala simultânea** | **−12,9 a −14,2 dB** | **−4,3 a −5,6 dB** |
| **SI-SDR na fala simultânea** (sem AEC: +5 dB) | **−10,5 a −11,3 dB** | **−0,2 a +0,7 dB** |
| CPU por quadro de 10 ms | 0,06 ms | 0,24–0,27 ms (`-O2`, sem ajuste de SIMD) |

No sinal sintético, o padrão é o mesmo: o C++ atenua a fala local em 7,8–9,3 dB, e o `sonora` em 11,2–17,1 dB.

**Conclusão da comparação:**
- O AEC3 original **também** atenua um pouco quem fala durante a fala simultânea (−5 dB, perceptível mas aceitável). Isso é comportamento do algoritmo.
- O `sonora` atenua **~9 dB a mais** que o original. Isso **é um desvio do port** (ou de versão: o `sonora` pode portar um AEC3 mais novo, com ajustes padrão mais agressivos), não um limite do AEC3.
- **O `sonora` não serve como está para viva-voz no produto.**

### AEC do próprio Windows: Voice Capture DSP (S3b-2, opção escolhida em 23/11/2026)

- **Componente:** `CLSID_CWMAudioAEC` (Voice Capture DSP, parte do Windows desde o Vista, presente no 10 e no 11), em
  **modo filtro**: o app entrega microfone (fluxo 0) e referência do alto-falante (fluxo 1) e recebe o microfone limpo.
  Implementação em [`spikes/s3-aec/src/windsp.rs`](../s3-aec/src/windsp.rs) (`windows` 0.62, DMO + `IPropertyStore`).
  As chaves `MFPKEY_WMAAECMA_*` foram conferidas no `wmcodecdsp.h` do SDK 10.0.26100.
- **Mesmos sinais e métricas.** Variantes testadas: configuração padrão; "só AEC" (NS/AGC desligados, cauda de 512 ms);
  e **padrão com compensação de atraso** (o app adianta a referência pelo atraso conhecido do caminho de áudio, com erro residual de 20, 50 ou 80 ms).
- **Logs:** `spikes/s3-aec/logs/run-win-fala.md`, `run-win-sint.md`, `run-win-fala-residual-50.md`, `run-win-fala-residual-80.md`.

**Fala real (TTS), 4 atrasos de eco:**

| Métrica | `sonora` | WebRTC C++ | Windows DSP sem compensação | **Windows DSP + compensação (erro 20 ms)** |
|---|---|---|---|---|
| ERLE | 36–38 dB | 26–37 dB | 42 dB (20–60 ms) · 16 dB (120 ms) · **0,7 dB (250 ms, não converge)** | **41–44 dB** |
| Fala local na fala simultânea | −13 a −14 dB | −4 a −6 dB | −1,1 dB | **−1,1 a −1,2 dB** |
| SI-SDR na fala simultânea (sem AEC: +5 dB) | −11 dB | 0 dB | +12 dB | **+11,6 a +13,1 dB** |
| Fala local sozinha | −0,3 dB | −0,2 dB | −0,8 dB | −0,8 dB |
| Latência de processamento | 7,6 ms | 7,9 ms | 10 ms | 10 ms |
| CPU por quadro de 10 ms | 0,06 ms | 0,25 ms | 0,04 ms | **0,04 ms** |

**Tolerância ao erro da estimativa de atraso** (fala real, atrasos de 120 e 250 ms):
erro de 20 ms: 42–44 dB · erro de 50 ms: **41–44 dB** · erro de 80 ms: 32–33 dB. A fala local fica preservada (−1,1 dB) em todos.

**Conclusão:**
- O Voice Capture DSP é o **melhor dos três na fala simultânea**: quase não mexe na voz local e ainda tira o eco.
- Sozinho, ele **falha com atraso grande** (≥ 120 ms). Com **compensação de atraso**, que o app faz atrasando a referência pela latência
  de saída + entrada que o WASAPI informa, ele atinge 41–44 dB e tolera erro de até ~50 ms sem perda.
- **Recomendação:** adotar o Voice Capture DSP em modo filtro + compensação de atraso como AEC padrão do Ponte no Windows.
  O WebRTC C++ fica como alternativa documentada, e o `sonora` sai da arquitetura de chamadas.

**Limites desta avaliação, que o teste acústico real e a chamada real (S3c) precisam cobrir:**
1. O caminho de eco simulado é linear. Alto-falante real de notebook distorce (eco não linear).
2. Não há deriva de relógio entre placa de saída e de entrada. No modo filtro, o DSP não compensa deriva: o app precisa reamostrar
   ou ressincronizar (a medir em chamadas de 30 min).
3. A estimativa real do atraso vem de `IAudioClient::GetStreamLatency` mais as posições de buffer. A precisão precisa ser medida no hardware.
4. É uma API antiga (DMO). Ela continua no Windows 10/11, mas o Windows 11 oferece o AEC por APO (`IAcousticEchoCancellationControl`, 22H2+),
   a avaliar quando houver máquina com Windows 11.

**Opções que estavam em aberto antes do teste do Windows DSP:**
1. **Usar o WebRTC original em C++ via FFI.** É a qualidade de referência. Exige compilar a lib no MSVC (meson suporta MSVC, mais o abseil), que é um spike novo de build. Recomendado.
2. **Reportar o desvio ao `sonora`** com estes sinais e métricas e ajudar a corrigir (ação pública, exige autorização). Mantém tudo em Rust, mas fica dependente do upstream.
3. **AEC do próprio Windows** (Voice Capture DSP / WASAPI "Communications"). Não depende de nós, mas a qualidade varia por driver e precisa ser medida da mesma forma.
   Se o original também atenuar, é comportamento do AEC3, e ajustamos. Se não, é defeito do port: reportamos e usamos o original.
3. Teste acústico real: alto-falante do notebook + microfone, com você falando ao mesmo tempo que um áudio remoto toca.
4. Alternativa de reserva: o AEC do próprio Windows (captura WASAPI em modo "Communications" / Voice Capture DSP).

---

## S3b — Loopback de áudio no Windows (23/11/2026)

- **Comando:** `whatsapp-rust-voip-cli.exe loopback`. Faz microfone → Opus → protect/unprotect E2E-SRTP → Opus → saída,
  pela mesma pilha `voip` da biblioteca, com áudio via `cpal` (WASAPI).
- **Dispositivos escolhidos automaticamente** (padrão do Windows): entrada `Microphone (Fifine Microphone)` a 48 kHz, 1 canal, F32;
  saída `Alto-falantes (Realtek(R) Audio)` a 48 kHz, 2 canais, F32 (fone conectado no jack).
- **Resultado percebido pelo usuário:** "ouvi bem no fone", com voz clara e pequeno atraso.
- **Log** (`spikes/s3-aec/logs/loopback.log`): 800 quadros de 60 ms em 48 s, com cadência exata e **nenhum** erro, underrun ou overrun.
- **Medição durante o loopback** (10 s): CPU **0,9 % de um núcleo** (0,08 % da máquina); memória privada **2,2 MB**,
  working set 24 MB; 26 threads.

**Conclusão S3b:** captura, codificação Opus, SRTP, decodificação e reprodução funcionam no Windows com custo desprezível.
Ainda não foi testado: o caminho MLow (codec padrão das chamadas), troca de dispositivo durante a chamada e o AEC integrado ao fluxo real.

## S3b-3 — Teste acústico real do cancelamento de eco (23/11/2026)

**Método.** Ferramenta [`spikes/s3-aec/src/bin/acustico.rs`](../s3-aec/src/bin/acustico.rs), com `cpal`/WASAPI e os dispositivos
padrão (microfone USB Fifine, saída Realtek, ambos a 48 kHz):
1. **`acustico eco`:** toca 1 s de silêncio, um chirp de 0,5 s (300–4000 Hz) e 30 s de fala (TTS Zira) pelo alto-falante,
   gravando o microfone ao mesmo tempo. Registra os timestamps WASAPI de cada bloco de entrada e de saída.
2. **`acustico voz`:** grava 8 s do usuário falando sozinho, sem nada tocando.
3. **`acustico analisar`:**
   - mede o atraso real pelo chirp e pela correlação da fala, e compara com o atraso informado pelos timestamps;
   - mede a deriva de relógio;
   - monta a fala simultânea somando a voz gravada ao eco real gravado (superposição acústica linear);
   - avalia os AECs a 16 kHz.

Duas rodadas: na 1ª, volume a 70 % e microfone na posição normal; na 2ª, volume a 100 % e microfone a ~30 cm da caixa (estresse).
Gravações em `spikes/s3-aec/acustico/` (1ª rodada em `rodada1/`), logs em `logs/acustico-*.md`.

**Atraso e relógio:**

| | Rodada 1 | Rodada 2 |
|---|---|---|
| Atraso informado pelo Windows (timestamps WASAPI via `cpal`) | 12,9 ms | 13,0 ms |
| Atraso medido: chirp / correlação da fala | 41,8 / 55,2 ms | 22,2 / 24,3 ms |
| Erro do informado | **29–42 ms** | **9–11 ms** |
| Deriva de relógio saída × entrada (placas diferentes) | +1,6 ppm (2,9 ms em 30 min) | +1,8 ppm (3,2 ms em 30 min) |

- O atraso informado é **constante**, mas o real **varia 20–30 ms entre execuções** (jitter de início dos streams). O informado não serve sozinho.
- O erro observado (≤ 42 ms) fica **dentro da tolerância** medida na simulação (~50 ms). Hardware com latência maior, como caixas Bluetooth
  (150–250 ms), passaria do limite. **Decisão:** o Ponte terá um **estimador de atraso por correlação** (referência × microfone,
  no início da chamada e periodicamente), usando o informado só como palpite inicial.
- **A deriva de relógio é desprezível** entre um microfone USB e a placa interna: 3 ms em 30 min. Não exige reamostragem para chamadas típicas.

**Cancelamento de eco com eco real (rodada 2, estresse):**

Ruído de fundo −43,5 dBFS; eco −36,3 dBFS (só 7,2 dB acima do ruído); voz local 1,5 dB abaixo do eco no trecho de fala simultânea.

| AEC | Saída no trecho de eco | Eco residual relativo ao ruído | Voz local na fala simultânea | SI-SDR (sem AEC → com) |
|---|---|---|---|---|
| **Windows DSP, sem compensação** | −50,3 dBFS | **6,8 dB abaixo do ruído** | **−3,6 dB** | −1,6 → +0,9 |
| **Windows DSP + compensação (informado)** | −48,6 dBFS | 5,2 dB abaixo | **−2,9 dB** | −1,6 → +2,2 |
| Windows DSP + compensação (medido) | −50,1 dBFS | 6,6 dB abaixo | −3,3 dB | −1,6 → +1,1 |
| `sonora` | −46,5 dBFS | 3,1 dB abaixo | **−12,5 dB** | −1,6 → −9,2 |

A rodada 1 teve o mesmo padrão, com eco só 3,9 dB acima do ruído: Windows DSP −3,3 dB na voz local, `sonora` −9,7 dB.

**Interpretação:**
- Com eco real, incluindo a distorção do alto-falante a 100 %, o **Windows DSP elimina o eco até abaixo do ruído de fundo**: a supressão de ruído padrão
  também tira parte do ruído. A voz local perde só ~3 dB na fala simultânea.
- O `sonora` confirma o problema da simulação: abafa a voz local em 11–12 dB.
- **Limite do teste:** o ruído de fundo alto do microfone USB (−43,5 dBFS) impede medir ERLE profundo; só dá para afirmar que o eco
  some abaixo do ruído. Um microfone embutido de notebook, mais perto do alto-falante, seria um teste ainda mais duro.
- Como o atraso real foi pequeno (22–24 ms), "sem compensação" já funciona aqui. A compensação vale para hardware com latência maior.

**Conclusão S3b-3:** o hardware real **confirma a escolha do Windows Voice Capture DSP**. A compensação deve vir de um estimador de
atraso por correlação, e não só do atraso informado pelo Windows. A deriva de relógio não é problema nesta máquina.

## Conclusão parcial

A pilha de chamadas **compila no Windows**, e o cancelamento de eco é **viável em desempenho e em redução de eco**.
A **preservação da fala simultânea está em aberto** e precisa de S3b. A chamada real (S3c) depende dos números de homologação.
O portão de decisão do S3 **ainda não pode ser declarado aprovado**.
