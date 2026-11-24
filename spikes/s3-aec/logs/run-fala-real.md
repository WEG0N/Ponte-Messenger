== S3a: cancelamento de eco (sonora / WebRTC AEC3 em Rust puro), 16 kHz, quadros de 10 ms ==
Sinais: FALA REAL (TTS do Windows: Zira en-US remoto, Maria pt-BR local), 30 s por cenário.
 Critérios: ERLE ≥ 20 dB; fala simultânea melhor que sem AEC;
atenuação da fala local isolada ≥ −3 dB; CPU < 2 % de um núcleo (fator de tempo real < 0,02).

| Atraso do eco | Config. | ERLE (dB) | Converge em | SI-SDR fala simult. (sem AEC → com) | Ganho da fala local na fala simult. (dB) | Fala local isolada (dB) | Atraso de processamento | Fator tempo real | ms/quadro (média · p99) |
|---|---|---|---|---|---|---|---|---|---|
| 20 ms | só AEC | 36.7 | 1 s | 5.8 → -10.7 | -13.7 | -0.3 | 7.6 ms | 0.0213 | 0.213 · 0.606 |
| 20 ms | AEC ajustado | 36.7 | 1 s | 5.8 → -10.7 | -14.2 | -0.3 | 7.6 ms | 0.0212 | 0.212 · 0.666 |
| 20 ms | AEC+NS+AGC2 | 48.8 | 1 s | 5.8 → -10.7 | -13.8 | -0.3 | 13.6 ms | 0.0238 | 0.237 · 1.132 |
| 60 ms | só AEC | 36.4 | 1 s | 5.0 → -10.5 | -12.9 | -0.3 | 7.6 ms | 0.0258 | 0.258 · 2.082 |
| 60 ms | AEC ajustado | 36.4 | 1 s | 5.0 → -10.8 | -13.6 | -0.3 | 7.6 ms | 0.0173 | 0.173 · 0.299 |
| 60 ms | AEC+NS+AGC2 | 48.4 | 1 s | 5.0 → -10.2 | -12.8 | -0.3 | 13.6 ms | 0.0358 | 0.358 · 3.619 |
| 120 ms | só AEC | 37.0 | 1 s | 5.0 → -11.3 | -14.1 | -0.3 | 7.6 ms | 0.0271 | 0.271 · 2.226 |
| 120 ms | AEC ajustado | 37.0 | 1 s | 5.0 → -11.3 | -14.7 | -0.3 | 7.6 ms | 0.0201 | 0.201 · 0.321 |
| 120 ms | AEC+NS+AGC2 | 48.2 | 1 s | 5.0 → -11.3 | -14.1 | -0.3 | 13.6 ms | 0.0217 | 0.217 · 0.319 |
| 250 ms | só AEC | 37.6 | 1 s | 4.9 → -11.3 | -14.2 | -0.3 | 7.6 ms | 0.0192 | 0.192 · 0.252 |
| 250 ms | AEC ajustado | 37.6 | 1 s | 4.9 → -11.8 | -15.8 | -0.3 | 7.6 ms | 0.0192 | 0.192 · 0.404 |
| 250 ms | AEC+NS+AGC2 | 49.6 | 1 s | 4.9 → -11.3 | -14.3 | -0.3 | 13.6 ms | 0.0191 | 0.191 · 0.290 |

Critérios (só AEC, todos os atrasos): NÃO atendidos — ver tabela
