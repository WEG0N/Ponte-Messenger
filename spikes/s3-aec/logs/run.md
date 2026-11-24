== S3a: cancelamento de eco (sonora / WebRTC AEC3 em Rust puro), 16 kHz, quadros de 10 ms ==
Sinais sintéticos, 30 s por cenário. Critérios: ERLE ≥ 20 dB; fala simultânea melhor que sem AEC;
atenuação da fala local isolada ≥ −3 dB; CPU < 2 % de um núcleo (fator de tempo real < 0,02).

| Atraso do eco | Config. | ERLE (dB) | Converge em | SI-SDR fala simult. (sem AEC → com) | Ganho da fala local na fala simult. (dB) | Fala local isolada (dB) | Atraso de processamento | Fator tempo real | ms/quadro (média · p99) |
|---|---|---|---|---|---|---|---|---|---|
| 20 ms | só AEC | 41.1 | 1 s | 5.6 → -5.9 | -12.5 | -0.6 | 7.9 ms | 0.0081 | 0.081 · 0.146 |
| 20 ms | AEC ajustado | 41.1 | 1 s | 5.6 → -6.2 | -13.3 | -0.6 | 7.9 ms | 0.0080 | 0.080 · 0.143 |
| 20 ms | AEC+NS+AGC2 | 53.4 | 1 s | 5.6 → -6.5 | -13.5 | -0.7 | 13.9 ms | 0.0086 | 0.086 · 0.129 |
| 60 ms | só AEC | 42.0 | 1 s | 5.4 → -5.1 | -11.2 | -0.5 | 7.9 ms | 0.0076 | 0.076 · 0.113 |
| 60 ms | AEC ajustado | 42.0 | 1 s | 5.4 → -5.7 | -12.3 | -0.5 | 7.9 ms | 0.0070 | 0.070 · 0.101 |
| 60 ms | AEC+NS+AGC2 | 54.0 | 1 s | 5.4 → -5.5 | -11.7 | -0.5 | 13.9 ms | 0.0087 | 0.087 · 0.158 |
| 120 ms | só AEC | 40.9 | 1 s | 4.2 → -8.2 | -17.1 | -0.4 | 7.9 ms | 0.0086 | 0.086 · 0.162 |
| 120 ms | AEC ajustado | 40.9 | 1 s | 4.2 → -8.6 | -18.5 | -0.4 | 7.9 ms | 0.0068 | 0.068 · 0.097 |
| 120 ms | AEC+NS+AGC2 | 52.8 | 1 s | 4.2 → -8.8 | -17.7 | -0.5 | 13.9 ms | 0.0088 | 0.088 · 0.133 |
| 250 ms | só AEC | 41.2 | 1 s | 5.0 → -6.2 | -13.5 | -0.8 | 7.9 ms | 0.0074 | 0.074 · 0.121 |
| 250 ms | AEC ajustado | 41.2 | 1 s | 5.0 → -6.9 | -14.7 | -0.8 | 7.9 ms | 0.0068 | 0.068 · 0.105 |
| 250 ms | AEC+NS+AGC2 | 53.3 | 1 s | 5.0 → -6.8 | -14.2 | -0.9 | 13.9 ms | 0.0077 | 0.077 · 0.103 |

Critérios (só AEC, todos os atrasos): NÃO atendidos — ver tabela
