// Referência S3: WebRTC Audio Processing original (C++, pacote libwebrtc-audio-processing-1 do Ubuntu).
// Uso: aecref <far.f32> <mic.f32> <out.f32>
// Arquivos: f32 little-endian, mono, 16 kHz. Mesma configuração do lado Rust (`sonora`, variante "só AEC"):
// AEC3 ligado, modo não-mobile, sem NS/AGC/HPF, atraso informado = 0 (o AEC estima sozinho), quadros de 10 ms.
#include <modules/audio_processing/include/audio_processing.h>

#include <chrono>
#include <cstdio>
#include <fstream>
#include <vector>

static std::vector<float> read_f32(const char* p) {
  std::ifstream f(p, std::ios::binary);
  std::vector<char> b((std::istreambuf_iterator<char>(f)), std::istreambuf_iterator<char>());
  std::vector<float> v(b.size() / sizeof(float));
  std::memcpy(v.data(), b.data(), v.size() * sizeof(float));
  return v;
}

int main(int argc, char** argv) {
  if (argc != 4) { std::fprintf(stderr, "uso: aecref far.f32 mic.f32 out.f32\n"); return 2; }
  auto far = read_f32(argv[1]);
  auto mic = read_f32(argv[2]);
  const int sr = 16000, frame = sr / 100;
  const size_t n = std::min(far.size(), mic.size()) / frame * frame;
  std::vector<float> out(n, 0.0f), rdst(frame);

  webrtc::AudioProcessing::Config cfg;
  cfg.echo_canceller.enabled = true;
  cfg.echo_canceller.mobile_mode = false;
  cfg.high_pass_filter.enabled = false;
  cfg.noise_suppression.enabled = false;
  cfg.gain_controller1.enabled = false;
  cfg.gain_controller2.enabled = false;
  auto apm = webrtc::AudioProcessingBuilder().Create();
  apm->ApplyConfig(cfg);
  webrtc::StreamConfig sc(sr, 1);

  auto t0 = std::chrono::steady_clock::now();
  for (size_t i = 0; i < n; i += frame) {
    const float* r[1] = {far.data() + i};
    float* ro[1] = {rdst.data()};
    apm->ProcessReverseStream(r, sc, sc, ro);
    apm->set_stream_delay_ms(0);
    const float* c[1] = {mic.data() + i};
    float* co[1] = {out.data() + i};
    apm->ProcessStream(c, sc, sc, co);
  }
  double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
  std::ofstream o(argv[3], std::ios::binary);
  o.write(reinterpret_cast<const char*>(out.data()), out.size() * sizeof(float));
  std::printf("frames=%zu ms_total=%.1f ms_per_frame=%.4f\n", n / frame, ms, ms / (n / frame));
  return 0;
}
