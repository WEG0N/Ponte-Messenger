== S3b-3: teste acústico real ==
{"fs":48000,"in_device":"Microphone (Fifine Microphone)","out_device":"Alto-falantes (Realtek(R) Audio)",
atraso INFORMADO pelo Windows (timestamps WASAPI): 13.0 ms
atraso MEDIDO (chirp, alto-falante → microfone):    22.2 ms
diferença (caminho acústico + erro da estimativa):  9.3 ms
deriva de relógio saída × entrada: +1.8 ppm (+3.2 ms em 30 min)
atraso MEDIDO (fala, correlação ±500 ms):          24.3 ms (pico/média = 35.2)
níveis no trecho de fala simultânea: eco -36.6 dBFS · voz local -38.1 dBFS (razão voz/eco -1.5 dB)
ruído de fundo -43.5 dBFS · eco no trecho de fala -36.3 dBFS · eco acima do ruído (teto do ERLE medível) 7.2 dB

| AEC | ERLE eco real (mediana 1 s) | Saída no trecho de eco (dBFS) | Eco residual acima do ruído | SI-SDR fala simult. (sem AEC → com) | Ganho da voz local (dB) |
|---|---|---|---|---|---|
| Windows DSP, sem compensação | 17.3 dB | -50.3 | -6.8 dB | -1.6 → 0.9 | -3.6 |
| Windows DSP + compensação pelo atraso INFORMADO | 16.8 dB | -48.6 | -5.2 dB | -1.6 → 2.2 | -2.9 |
| Windows DSP + compensação pelo atraso MEDIDO | 17.2 dB | -50.1 | -6.6 dB | -1.6 → 1.1 | -3.3 |
| sonora (Rust), sem compensação | 11.8 dB | -46.5 | -3.1 dB | -1.6 → -9.2 | -12.5 |
| sonora (Rust) + compensação pelo atraso MEDIDO | 11.7 dB | -46.5 | -3.0 dB | -1.6 → -8.3 | -11.0 |
