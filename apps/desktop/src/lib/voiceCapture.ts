// Captura do microfone para mensagem de voz (D06): áudio a 48 kHz mono, convertido para PCM 16 bits e mandado ao
// núcleo em pedaços de ~100 ms, sempre em ordem. A codificação Opus e o arquivo Ogg são feitos no núcleo.
import { commands } from "./ipc/bindings";

/** Float [-1, 1] → inteiro de 16 bits (com saturação). */
export function toInt16(f: Float32Array): number[] {
  const out = new Array<number>(f.length);
  for (let i = 0; i < f.length; i++) {
    const s = Math.max(-1, Math.min(1, f[i]!));
    out[i] = s < 0 ? Math.round(s * 0x8000) : Math.round(s * 0x7fff);
  }
  return out;
}

export class VoiceCapture {
  private ctx: AudioContext | null = null;
  private stream: MediaStream | null = null;
  private node: ScriptProcessorNode | null = null;
  private pending: number[] = [];
  private chain: Promise<unknown> = Promise.resolve();
  private timer: number | undefined;
  private failed: unknown = null;
  /** Nível atual (0–1), para o indicador na tela. */
  level = 0;

  async start(): Promise<void> {
    await commands.voiceStart();
    this.stream = await navigator.mediaDevices.getUserMedia({
      audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
    });
    this.ctx = new AudioContext({ sampleRate: 48_000 });
    const src = this.ctx.createMediaStreamSource(this.stream);
    this.node = this.ctx.createScriptProcessor(4096, 1, 1);
    this.node.onaudioprocess = (e) => {
      const d = e.inputBuffer.getChannelData(0);
      let peak = 0;
      for (let i = 0; i < d.length; i++) peak = Math.max(peak, Math.abs(d[i]!));
      this.level = peak;
      for (const v of toInt16(d)) this.pending.push(v);
    };
    src.connect(this.node);
    this.node.connect(this.ctx.destination); // necessário para o processamento rodar; a saída fica em silêncio
    this.timer = window.setInterval(() => this.flush(), 100);
  }

  private flush() {
    if (this.pending.length === 0) return;
    const chunk = this.pending;
    this.pending = [];
    this.chain = this.chain.then(() => commands.voiceChunk(chunk)).catch((e: unknown) => (this.failed = e));
  }

  /** Para a captura e espera todo o áudio chegar ao núcleo. */
  async stop(): Promise<void> {
    window.clearInterval(this.timer);
    if (this.node) this.node.onaudioprocess = null;
    this.flush();
    await this.chain;
    this.stream?.getTracks().forEach((t) => t.stop());
    await this.ctx?.close().catch(() => {});
    this.node = null;
    this.ctx = null;
    this.stream = null;
    if (this.failed) throw this.failed;
  }
}
