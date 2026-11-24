== S3a: cancelamento de eco (sonora / WebRTC AEC3 em Rust puro), 16 kHz, quadros de 10 ms ==
Sinais: FALA REAL (TTS do Windows: Zira en-US remoto, Maria pt-BR local), 30 s por cenário.
 Critérios: ERLE ≥ 20 dB; fala simultânea melhor que sem AEC;
atenuação da fala local isolada ≥ −3 dB; CPU < 2 % de um núcleo (fator de tempo real < 0,02).

| Atraso do eco | Config. | ERLE (dB) | Converge em | SI-SDR fala simult. (sem AEC → com) | Ganho da fala local na fala simult. (dB) | Fala local isolada (dB) | Atraso de processamento | Fator tempo real | ms/quadro (média · p99) |
|---|---|---|---|---|---|---|---|---|---|
| 20 ms | só AEC | 36.7 | 1 s | 5.8 → -10.7 | -13.7 | -0.3 | 7.6 ms | 0.0068 | 0.068 · 0.124 |
| 20 ms | AEC ajustado | 36.7 | 1 s | 5.8 → -10.7 | -14.2 | -0.3 | 7.6 ms | 0.0072 | 0.072 · 0.153 |
| 20 ms | AEC+NS+AGC2 | 48.8 | 1 s | 5.8 → -10.7 | -13.8 | -0.3 | 13.6 ms | 0.0087 | 0.087 · 0.149 |
| 20 ms | **Windows DSP (padrão)** | 41.4 | 1 s | 5.8 → 12.0 | -1.1 | -0.8 | 10.0 ms | 0.0050 | 0.050 · 0.050 |
| 20 ms | **Windows DSP (só AEC, 512 ms)** | 31.5 | 1 s | 5.8 → 12.2 | -1.1 | -0.8 | 10.0 ms | 0.0084 | 0.084 · 0.084 |
| 20 ms | **Windows DSP + compensação de atraso** | 41.4 | 1 s | 5.8 → 12.0 | -1.1 | -0.8 | 10.0 ms | 0.0046 | 0.046 · 0.046 |
| 60 ms | só AEC | 36.4 | 1 s | 5.0 → -10.5 | -12.9 | -0.3 | 7.6 ms | 0.0061 | 0.061 · 0.090 |
| 60 ms | AEC ajustado | 36.4 | 1 s | 5.0 → -10.8 | -13.6 | -0.3 | 7.6 ms | 0.0064 | 0.064 · 0.095 |
| 60 ms | AEC+NS+AGC2 | 48.4 | 1 s | 5.0 → -10.2 | -12.8 | -0.3 | 13.6 ms | 0.0079 | 0.079 · 0.139 |
| 60 ms | **Windows DSP (padrão)** | 42.3 | 1 s | 5.0 → 13.2 | -1.1 | -0.8 | 10.0 ms | 0.0038 | 0.038 · 0.038 |
| 60 ms | **Windows DSP (só AEC, 512 ms)** | 28.7 | 1 s | 5.0 → 13.2 | -1.1 | -0.8 | 10.0 ms | 0.0053 | 0.053 · 0.053 |
| 60 ms | **Windows DSP + compensação de atraso** | 42.5 | 1 s | 5.0 → 13.1 | -1.1 | -0.8 | 10.0 ms | 0.0037 | 0.037 · 0.037 |
| 120 ms | só AEC | 37.0 | 1 s | 5.0 → -11.3 | -14.1 | -0.3 | 7.6 ms | 0.0059 | 0.059 · 0.092 |
| 120 ms | AEC ajustado | 37.0 | 1 s | 5.0 → -11.3 | -14.7 | -0.3 | 7.6 ms | 0.0067 | 0.067 · 0.095 |
| 120 ms | AEC+NS+AGC2 | 48.2 | 1 s | 5.0 → -11.3 | -14.1 | -0.3 | 13.6 ms | 0.0082 | 0.082 · 0.109 |
| 120 ms | **Windows DSP (padrão)** | 15.8 | 1 s | 5.0 → 11.9 | -1.1 | -0.8 | 10.0 ms | 0.0040 | 0.040 · 0.040 |
| 120 ms | **Windows DSP (só AEC, 512 ms)** | 25.1 | 1 s | 5.0 → 12.7 | -1.1 | -0.8 | 10.0 ms | 0.0048 | 0.048 · 0.048 |
| 120 ms | **Windows DSP + compensação de atraso** | 42.1 | 1 s | 5.0 → 11.6 | -1.2 | -0.8 | 10.0 ms | 0.0036 | 0.036 · 0.036 |
| 250 ms | só AEC | 37.6 | 1 s | 4.9 → -11.3 | -14.2 | -0.3 | 7.6 ms | 0.0062 | 0.062 · 0.088 |
| 250 ms | AEC ajustado | 37.6 | 1 s | 4.9 → -11.8 | -15.8 | -0.3 | 7.6 ms | 0.0066 | 0.066 · 0.095 |
| 250 ms | AEC+NS+AGC2 | 49.6 | 1 s | 4.9 → -11.3 | -14.3 | -0.3 | 13.6 ms | 0.0090 | 0.090 · 0.174 |
| 250 ms | **Windows DSP (padrão)** | 0.7 | não convergiu | 4.9 → 4.0 | -1.2 | -0.8 | 10.0 ms | 0.0038 | 0.038 · 0.038 |
| 250 ms | **Windows DSP (só AEC, 512 ms)** | 11.9 | 3 s | 4.9 → 11.7 | -1.1 | -0.8 | 10.0 ms | 0.0049 | 0.049 · 0.049 |
| 250 ms | **Windows DSP + compensação de atraso** | 44.4 | 1 s | 4.9 → 13.1 | -1.2 | -0.8 | 10.0 ms | 0.0035 | 0.035 · 0.035 |

Critérios (só AEC, todos os atrasos): NÃO atendidos — ver tabela
