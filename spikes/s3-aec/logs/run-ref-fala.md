== S3a: cancelamento de eco (sonora / WebRTC AEC3 em Rust puro), 16 kHz, quadros de 10 ms ==
Sinais: FALA REAL (TTS do Windows: Zira en-US remoto, Maria pt-BR local), 30 s por cenário.
 Critérios: ERLE ≥ 20 dB; fala simultânea melhor que sem AEC;
atenuação da fala local isolada ≥ −3 dB; CPU < 2 % de um núcleo (fator de tempo real < 0,02).

| Atraso do eco | Config. | ERLE (dB) | Converge em | SI-SDR fala simult. (sem AEC → com) | Ganho da fala local na fala simult. (dB) | Fala local isolada (dB) | Atraso de processamento | Fator tempo real | ms/quadro (média · p99) |
|---|---|---|---|---|---|---|---|---|---|
| 20 ms | só AEC | 36.7 | 1 s | 5.8 → -10.7 | -13.7 | -0.3 | 7.6 ms | 0.0060 | 0.060 · 0.084 |
| 20 ms | AEC ajustado | 36.7 | 1 s | 5.8 → -10.7 | -14.2 | -0.3 | 7.6 ms | 0.0059 | 0.058 · 0.088 |
| 20 ms | AEC+NS+AGC2 | 48.8 | 1 s | 5.8 → -10.7 | -13.8 | -0.3 | 13.6 ms | 0.0081 | 0.081 · 0.110 |
| 20 ms | **WebRTC C++ (ref.)** | 35.4 | 1 s | 5.8 → 0.7 | -4.6 | -0.2 | 7.9 ms | 0.0242 | 0.242 · 0.242 |
| 60 ms | só AEC | 36.4 | 1 s | 5.0 → -10.5 | -12.9 | -0.3 | 7.6 ms | 0.0058 | 0.058 · 0.096 |
| 60 ms | AEC ajustado | 36.4 | 1 s | 5.0 → -10.8 | -13.6 | -0.3 | 7.6 ms | 0.0063 | 0.063 · 0.091 |
| 60 ms | AEC+NS+AGC2 | 48.4 | 1 s | 5.0 → -10.2 | -12.8 | -0.3 | 13.6 ms | 0.0081 | 0.081 · 0.110 |
| 60 ms | **WebRTC C++ (ref.)** | 26.4 | 1 s | 5.0 → 0.6 | -4.3 | -0.2 | 7.9 ms | 0.0243 | 0.243 · 0.243 |
| 120 ms | só AEC | 37.0 | 1 s | 5.0 → -11.3 | -14.1 | -0.3 | 7.6 ms | 0.0060 | 0.060 · 0.087 |
| 120 ms | AEC ajustado | 37.0 | 1 s | 5.0 → -11.3 | -14.7 | -0.3 | 7.6 ms | 0.0060 | 0.060 · 0.087 |
| 120 ms | AEC+NS+AGC2 | 48.2 | 1 s | 5.0 → -11.3 | -14.1 | -0.3 | 13.6 ms | 0.0082 | 0.082 · 0.112 |
| 120 ms | **WebRTC C++ (ref.)** | 36.1 | 1 s | 5.0 → -0.2 | -5.6 | -0.2 | 7.9 ms | 0.0246 | 0.246 · 0.246 |
| 250 ms | só AEC | 37.6 | 1 s | 4.9 → -11.3 | -14.2 | -0.3 | 7.6 ms | 0.0060 | 0.060 · 0.086 |
| 250 ms | AEC ajustado | 37.6 | 1 s | 4.9 → -11.8 | -15.8 | -0.3 | 7.6 ms | 0.0065 | 0.065 · 0.091 |
| 250 ms | AEC+NS+AGC2 | 49.6 | 1 s | 4.9 → -11.3 | -14.3 | -0.3 | 13.6 ms | 0.0082 | 0.082 · 0.120 |
| 250 ms | **WebRTC C++ (ref.)** | 36.8 | 1 s | 4.9 → 0.2 | -5.1 | -0.2 | 7.9 ms | 0.0271 | 0.271 · 0.271 |

Critérios (só AEC, todos os atrasos): NÃO atendidos — ver tabela
