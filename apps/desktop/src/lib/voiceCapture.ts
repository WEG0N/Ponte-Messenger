// Captura do microfone para mensagem de voz (D06): áudio a 48 kHz mono, convertido para PCM 16 bits e mandado ao
// núcleo em pedaços de ~100 ms, sempre em ordem. A codificação Opus e o arquivo Ogg são feitos no núcleo.
// Pausar para de mandar áudio (o microfone continua aberto, para retomar sem atraso); uma cópia do que foi gravado
// fica na memória para ouvir antes de enviar (até PREVIEW_MAX_SECONDS; depois disso, só envia).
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

/** Gravação na tela: começo, pausa em andamento e tempo já pausado (ms). */
export type RecordingClock = { since: number; pausedAt: number | null; pausedTotal: number };

/** Tempo gravado (ms), sem as pausas. */
export function recordedMs(r: RecordingClock, now: number): number {
  return Math.max(0, (r.pausedAt ?? now) - r.since - r.pausedTotal);
}

/** Pausa ou retoma o relógio da gravação. */
export function togglePauseClock(r: RecordingClock, now: number): RecordingClock {
  return r.pausedAt == null ? { ...r, pausedAt: now } : { ...r, pausedAt: null, pausedTotal: r.pausedTotal + (now - r.pausedAt) };
}

/** Até quanto da gravação fica guardado para ouvir antes de enviar (~19 MB por 100 s). */
export const PREVIEW_MAX_SECONDS = 15 * 60;
const RATE = 48_000;

export class VoiceCapture {
  private ctx: AudioContext | null = null;
  private stream: MediaStream | null = null;
  private node: ScriptProcessorNode | null = null;
  private pending: number[] = [];
  private chain: Promise<unknown> = Promise.resolve();
  private timer: number | undefined;
  private failed: unknown = null;
  private copy: Float32Array[] = [];
  private copied = 0;
  private playing: AudioBufferSourceNode | null = null;
  /** Nível atual (0–1), para o indicador na tela. */
  level = 0;
  /** Pausada: o áudio do microfone é ignorado. */
  paused = false;

  async start(): Promise<void> {
    await commands.voiceStart();
    this.stream = await navigator.mediaDevices.getUserMedia({
      audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
    });
    this.ctx = new AudioContext({ sampleRate: RATE });
    const src = this.ctx.createMediaStreamSource(this.stream);
    this.node = this.ctx.createScriptProcessor(4096, 1, 1);
    this.node.onaudioprocess = (e) => {
      if (this.paused) {
        this.level = 0;
        return;
      }
      const d = e.inputBuffer.getChannelData(0);
      if (this.copied + d.length <= PREVIEW_MAX_SECONDS * RATE) {
        this.copy.push(new Float32Array(d));
        this.copied += d.length;
      }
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

  pause() {
    this.paused = true;
    this.flush();
  }

  resume() {
    this.stopPreview();
    this.paused = false;
  }

  /** Dá para ouvir tudo o que foi gravado (a cópia não passou do limite). */
  get canPreview(): boolean {
    return this.copied > 0 && this.copied < PREVIEW_MAX_SECONDS * RATE;
  }

  /** Toca o que foi gravado até agora; `onEnd` quando acaba ou é parado. */
  preview(onEnd: () => void) {
    this.stopPreview();
    const ctx = this.ctx;
    if (!ctx || !this.canPreview) return;
    const buf = ctx.createBuffer(1, this.copied, RATE);
    const out = buf.getChannelData(0);
    let at = 0;
    for (const c of this.copy) {
      out.set(c, at);
      at += c.length;
    }
    const src = ctx.createBufferSource();
    src.buffer = buf;
    src.connect(ctx.destination);
    src.onended = () => {
      if (this.playing === src) this.playing = null;
      onEnd();
    };
    this.playing = src;
    src.start();
  }

  stopPreview() {
    const p = this.playing;
    this.playing = null;
    try {
      p?.stop();
    } catch {
      /* já tinha acabado */
    }
  }

  /** Para a captura e espera todo o áudio chegar ao núcleo. */
  async stop(): Promise<void> {
    this.stopPreview();
    this.copy = [];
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
