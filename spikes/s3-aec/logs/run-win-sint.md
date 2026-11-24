== S3a: cancelamento de eco (sonora / WebRTC AEC3 em Rust puro), 16 kHz, quadros de 10 ms ==
Sinais: sintéticos, 30 s por cenário.
 Critérios: ERLE ≥ 20 dB; fala simultânea melhor que sem AEC;
atenuação da fala local isolada ≥ −3 dB; CPU < 2 % de um núcleo (fator de tempo real < 0,02).

| Atraso do eco | Config. | ERLE (dB) | Converge em | SI-SDR fala simult. (sem AEC → com) | Ganho da fala local na fala simult. (dB) | Fala local isolada (dB) | Atraso de processamento | Fator tempo real | ms/quadro (média · p99) |
|---|---|---|---|---|---|---|---|---|---|
| 20 ms | só AEC | 41.1 | 1 s | 5.6 → -5.9 | -12.5 | -0.6 | 7.9 ms | 0.0073 | 0.073 · 0.126 |
| 20 ms | AEC ajustado | 41.1 | 1 s | 5.6 → -6.2 | -13.3 | -0.6 | 7.9 ms | 0.0072 | 0.072 · 0.144 |
| 20 ms | AEC+NS+AGC2 | 53.4 | 1 s | 5.6 → -6.5 | -13.5 | -0.7 | 13.9 ms | 0.0095 | 0.095 · 0.195 |
| 20 ms | **Windows DSP (padrão)** | 42.5 | 1 s | 5.6 → 13.3 | -1.3 | -0.9 | 10.0 ms | 0.0061 | 0.061 · 0.061 |
| 20 ms | **Windows DSP (só AEC, 512 ms)** | 29.8 | 1 s | 5.6 → 13.4 | -1.3 | -0.9 | 10.0 ms | 0.0062 | 0.062 · 0.062 |
| 20 ms | **Windows DSP + compensação de atraso** | 42.5 | 1 s | 5.6 → 13.3 | -1.3 | -0.9 | 10.0 ms | 0.0044 | 0.044 · 0.044 |
| 60 ms | só AEC | 42.0 | 1 s | 5.4 → -5.1 | -11.2 | -0.5 | 7.9 ms | 0.0062 | 0.062 · 0.090 |
| 60 ms | AEC ajustado | 42.0 | 1 s | 5.4 → -5.7 | -12.3 | -0.5 | 7.9 ms | 0.0059 | 0.059 · 0.085 |
| 60 ms | AEC+NS+AGC2 | 54.0 | 1 s | 5.4 → -5.5 | -11.7 | -0.5 | 13.9 ms | 0.0071 | 0.071 · 0.110 |
| 60 ms | **Windows DSP (padrão)** | 28.0 | 1 s | 5.4 → 13.2 | -1.3 | -0.9 | 10.0 ms | 0.0038 | 0.038 · 0.038 |
| 60 ms | **Windows DSP (só AEC, 512 ms)** | 22.8 | 1 s | 5.4 → 13.4 | -1.3 | -0.9 | 10.0 ms | 0.0046 | 0.046 · 0.046 |
| 60 ms | **Windows DSP + compensação de atraso** | 33.9 | 1 s | 5.4 → 13.7 | -1.2 | -0.9 | 10.0 ms | 0.0042 | 0.042 · 0.042 |
| 120 ms | só AEC | 40.9 | 1 s | 4.2 → -8.2 | -17.1 | -0.4 | 7.9 ms | 0.0064 | 0.064 · 0.089 |
| 120 ms | AEC ajustado | 40.9 | 1 s | 4.2 → -8.6 | -18.5 | -0.4 | 7.9 ms | 0.0070 | 0.070 · 0.124 |
| 120 ms | AEC+NS+AGC2 | 52.8 | 1 s | 4.2 → -8.8 | -17.7 | -0.5 | 13.9 ms | 0.0087 | 0.087 · 0.121 |
| 120 ms | **Windows DSP (padrão)** | 17.8 | 1 s | 4.2 → 13.1 | -1.3 | -0.8 | 10.0 ms | 0.0041 | 0.041 · 0.041 |
| 120 ms | **Windows DSP (só AEC, 512 ms)** | 18.8 | 1 s | 4.2 → 13.2 | -1.3 | -0.8 | 10.0 ms | 0.0068 | 0.068 · 0.068 |
| 120 ms | **Windows DSP + compensação de atraso** | 38.2 | 1 s | 4.2 → 13.2 | -1.3 | -0.8 | 10.0 ms | 0.0046 | 0.046 · 0.046 |
| 250 ms | só AEC | 41.2 | 1 s | 5.0 → -6.2 | -13.5 | -0.8 | 7.9 ms | 0.0071 | 0.071 · 0.102 |
| 250 ms | AEC ajustado | 41.2 | 1 s | 5.0 → -6.9 | -14.7 | -0.8 | 7.9 ms | 0.0071 | 0.071 · 0.121 |
| 250 ms | AEC+NS+AGC2 | 53.3 | 1 s | 5.0 → -6.8 | -14.2 | -0.9 | 13.9 ms | 0.0167 | 0.167 · 0.991 |
| 250 ms | **Windows DSP (padrão)** | 0.5 | não convergiu | 5.0 → 4.3 | -1.2 | -0.9 | 10.0 ms | 0.0039 | 0.039 · 0.039 |
| 250 ms | **Windows DSP (só AEC, 512 ms)** | 14.5 | 1 s | 5.0 → 13.1 | -1.2 | -0.9 | 10.0 ms | 0.0054 | 0.054 · 0.054 |
| 250 ms | **Windows DSP + compensação de atraso** | 47.2 | 1 s | 5.0 → 12.9 | -1.3 | -0.9 | 10.0 ms | 0.0036 | 0.036 · 0.036 |

Critérios (só AEC, todos os atrasos): NÃO atendidos — ver tabela
