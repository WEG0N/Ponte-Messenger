== S3b-3: teste acústico real ==
{"fs":48000,"in_device":"Microphone (Fifine Microphone)","out_device":"Alto-falantes (Realtek(R) Audio)",
atraso INFORMADO pelo Windows (timestamps WASAPI): 12.9 ms
atraso MEDIDO (chirp, alto-falante → microfone):    41.8 ms
diferença (caminho acústico + erro da estimativa):  29.0 ms
deriva de relógio saída × entrada: +1.6 ppm (+2.9 ms em 30 min)
atraso MEDIDO (fala, correlação ±500 ms):          55.2 ms (pico/média = 16.6)
níveis no trecho de fala simultânea: eco -42.4 dBFS · voz local -38.1 dBFS (razão voz/eco +4.3 dB)
ruído de fundo -45.3 dBFS · eco no trecho de fala -41.5 dBFS · eco acima do ruído (teto do ERLE medível) 3.9 dB

| AEC | ERLE eco real (mediana 1 s) | Saída no trecho de eco (dBFS) | Eco residual acima do ruído | SI-SDR fala simult. (sem AEC → com) | Ganho da voz local (dB) |
|---|---|---|---|---|---|
| Windows DSP, sem compensação | 12.2 dB | -52.5 | -7.1 dB | 4.3 → 2.1 | -3.3 |
| Windows DSP + compensação pelo atraso INFORMADO | 11.8 dB | -52.1 | -6.8 dB | 4.3 → 3.2 | -2.7 |
| Windows DSP + compensação pelo atraso MEDIDO | 11.8 dB | -52.4 | -7.0 dB | 4.3 → 1.6 | -3.7 |
| sonora (Rust), sem compensação | 7.3 dB | -48.1 | -2.8 dB | 4.3 → -7.0 | -9.7 |
| sonora (Rust) + compensação pelo atraso MEDIDO | 7.1 dB | -47.9 | -2.5 dB | 4.3 → -7.2 | -10.1 |
