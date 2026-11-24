== S3a: cancelamento de eco (sonora / WebRTC AEC3 em Rust puro), 16 kHz, quadros de 10 ms ==
Sinais: sintéticos, 30 s por cenário.
 Critérios: ERLE ≥ 20 dB; fala simultânea melhor que sem AEC;
atenuação da fala local isolada ≥ −3 dB; CPU < 2 % de um núcleo (fator de tempo real < 0,02).

| Atraso do eco | Config. | ERLE (dB) | Converge em | SI-SDR fala simult. (sem AEC → com) | Ganho da fala local na fala simult. (dB) | Fala local isolada (dB) | Atraso de processamento | Fator tempo real | ms/quadro (média · p99) |
|---|---|---|---|---|---|---|---|---|---|
| 20 ms | só AEC | 41.1 | 1 s | 5.6 → -5.9 | -12.5 | -0.6 | 7.9 ms | 0.0064 | 0.064 · 0.090 |
| 20 ms | AEC ajustado | 41.1 | 1 s | 5.6 → -6.2 | -13.3 | -0.6 | 7.9 ms | 0.0060 | 0.060 · 0.086 |
| 20 ms | AEC+NS+AGC2 | 53.4 | 1 s | 5.6 → -6.5 | -13.5 | -0.7 | 13.9 ms | 0.0069 | 0.069 · 0.108 |
| 20 ms | **WebRTC C++ (ref.)** | 28.8 | 1 s | 5.6 → -2.1 | -8.9 | -0.1 | 8.0 ms | 0.0268 | 0.268 · 0.268 |
| 60 ms | só AEC | 42.0 | 1 s | 5.4 → -5.1 | -11.2 | -0.5 | 7.9 ms | 0.0061 | 0.061 · 0.087 |
| 60 ms | AEC ajustado | 42.0 | 1 s | 5.4 → -5.7 | -12.3 | -0.5 | 7.9 ms | 0.0056 | 0.056 · 0.085 |
| 60 ms | AEC+NS+AGC2 | 54.0 | 1 s | 5.4 → -5.5 | -11.7 | -0.5 | 13.9 ms | 0.0071 | 0.071 · 0.106 |
| 60 ms | **WebRTC C++ (ref.)** | 30.2 | 1 s | 5.4 → -1.0 | -7.8 | -0.1 | 8.0 ms | 0.0238 | 0.238 · 0.238 |
| 120 ms | só AEC | 40.9 | 1 s | 4.2 → -8.2 | -17.1 | -0.4 | 7.9 ms | 0.0059 | 0.059 · 0.081 |
| 120 ms | AEC ajustado | 40.9 | 1 s | 4.2 → -8.6 | -18.5 | -0.4 | 7.9 ms | 0.0067 | 0.067 · 0.093 |
| 120 ms | AEC+NS+AGC2 | 52.8 | 1 s | 4.2 → -8.8 | -17.7 | -0.5 | 13.9 ms | 0.0083 | 0.083 · 0.137 |
| 120 ms | **WebRTC C++ (ref.)** | 38.3 | 1 s | 4.2 → -1.7 | -9.3 | -0.1 | 8.0 ms | 0.0208 | 0.208 · 0.208 |
| 250 ms | só AEC | 41.2 | 1 s | 5.0 → -6.2 | -13.5 | -0.8 | 7.9 ms | 0.0062 | 0.062 · 0.093 |
| 250 ms | AEC ajustado | 41.2 | 1 s | 5.0 → -6.9 | -14.7 | -0.8 | 7.9 ms | 0.0060 | 0.060 · 0.086 |
| 250 ms | AEC+NS+AGC2 | 53.3 | 1 s | 5.0 → -6.8 | -14.2 | -0.9 | 13.9 ms | 0.0091 | 0.091 · 0.180 |
| 250 ms | **WebRTC C++ (ref.)** | 40.1 | 1 s | 5.0 → -1.1 | -8.4 | -0.3 | 8.0 ms | 0.0208 | 0.208 · 0.208 |

Critérios (só AEC, todos os atrasos): NÃO atendidos — ver tabela
