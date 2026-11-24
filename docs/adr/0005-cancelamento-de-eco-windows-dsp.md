# ADR 0005 — Cancelamento de eco: Windows Voice Capture DSP + estimador de atraso

**Status:** Aceito · **Data:** 23/11/2026 · **Evidência:** [S3](../../spikes/relatorios/S3-chamadas.md) (S3a, S3b-1, S3b-2, S3b-3)

## Contexto

A biblioteca não processa o áudio: captura, reprodução e cancelamento de eco (AEC) são do app. Três candidatos foram medidos
com os mesmos sinais e métricas: o `sonora` (port em Rust do WebRTC APM), o WebRTC APM original em C++ (1.3, no WSL) e o
**Voice Capture DSP do Windows** (`CLSID_CWMAudioAEC`, em modo filtro). O teste incluiu fala real (TTS) e eco acústico real
(alto-falante e microfone desta máquina).

## Decisão

1. O AEC padrão no Windows é o **Voice Capture DSP em modo filtro** (`SINGLE_CHANNEL_AEC`, `DMO_SOURCE_MODE = false`),
   alimentado pelo próprio Ponte com o microfone (fluxo 0) e a referência do que vai para o alto-falante (fluxo 1), a 16 kHz mono PCM16.
2. **Estimador de atraso por correlação.** O app estima o atraso entre referência e microfone (correlação normalizada, no início da chamada
   e depois periodicamente) e alinha a referência. O atraso informado pelo WASAPI serve só como palpite inicial.
3. O `sonora` **sai** da arquitetura de chamadas.
4. O **WebRTC APM em C++** fica como alternativa documentada, caso o DSP do Windows deixe de existir ou se comporte mal num tipo de hardware.
   Ele exigiria compilar no MSVC (meson + abseil).
5. Com fone de ouvido (sem eco acústico), o AEC continua ativo. O custo é desprezível (0,04 ms por quadro).

## Alternativas consideradas (fala real; detalhes no relatório)

| | `sonora` | WebRTC C++ | **Windows DSP + compensação** |
|---|---|---|---|
| Eco removido (simulação) | 36–38 dB | 26–37 dB | **41–44 dB** |
| Voz local na fala simultânea (simulação) | −13 a −14 dB | −4 a −6 dB | **−1 dB** |
| Eco real (estresse, 100 % de volume) | 3 dB abaixo do ruído | — | **7 dB abaixo do ruído** |
| Voz local na fala simultânea (eco real) | −12,5 dB | — | **−3 dB** |
| CPU por quadro de 10 ms | 0,06 ms | 0,25 ms | 0,04 ms |

## Consequências

- (+) A melhor preservação da voz local entre os três, com custo mínimo e sem código de DSP nosso.
- (−) Sozinho, o DSP falha com atraso ≥ 120 ms. A compensação é obrigatória, e o estimador precisa ser testado com Bluetooth (150–250 ms).
  Na simulação, ele tolera erro de ~50 ms.
- (−) Medido nesta máquina: o atraso informado pelo WASAPI erra 9–42 ms e varia entre execuções.
- (+) Deriva de relógio entre microfone USB e placa interna: ~1,7 ppm (3 ms em 30 min). Não exige reamostragem nas chamadas típicas.
- (−) É uma API antiga (DMO), presente no Windows 10/11. O AEC por APO do Windows 11 (`IAcousticEchoCancellationControl`, 22H2+) será avaliado
  quando houver máquina com Windows 11.
- (−) O ruído de fundo do microfone testado limitou a medição de ERLE profundo. A campanha final (ADR 0009) repete o teste com microfone embutido de notebook.
