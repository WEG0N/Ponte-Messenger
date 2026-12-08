// Criar figurinha (D11): a partir de uma imagem do computador, com recorte quadrado (arrastar e aproximar) e um
// texto opcional, vira uma figurinha WebP 512×512 (o próprio WebView2 codifica o WebP). "Recortar o fundo" deixa só a
// pessoa, com o modelo de recorte do desfoque de fundo das chamadas (roda no computador; nada é enviado).
import { useEffect, useRef, useState } from "react";
import { commands, type PreparedMedia } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { errorText, t } from "../../lib/i18n";
import { VoiceCapture } from "../../lib/voiceCapture";

/** Som da figurinha (0.1.14): até 15 s, gravado como as mensagens de voz. */
export const STICKER_SOUND_MAX = 15;

const SIZE = 512;
/** Limite do WhatsApp para figurinha estática. */
const MAX_BYTES = 100 * 1024;

function toWebp(c: HTMLCanvasElement, q: number): Promise<Blob | null> {
  return new Promise((r) => c.toBlob(r, "image/webp", q));
}

/** Lado da entrada e da máscara do modelo de recorte. */
const MASK = 256;

/** RGB 256×256 (a foto inteira esticada) → bytes para o modelo. */
export function rgbFromRgba(rgba: ArrayLike<number>): number[] {
  const out = new Array<number>((rgba.length / 4) * 3);
  for (let i = 0, j = 0; i < rgba.length; i += 4, j += 3) {
    out[j] = rgba[i]!;
    out[j + 1] = rgba[i + 1]!;
    out[j + 2] = rgba[i + 2]!;
  }
  return out;
}

/** Máscara (0–255 por ponto) → RGBA só com a opacidade, para recortar com "destination-in". */
export function alphaFromMask(mask: ArrayLike<number>): Uint8ClampedArray<ArrayBuffer> {
  const out = new Uint8ClampedArray(new ArrayBuffer(mask.length * 4));
  for (let i = 0; i < mask.length; i++) out[i * 4 + 3] = mask[i]!;
  return out;
}

/** Canvas 256×256 com a máscara da pessoa na foto (a foto inteira esticada, como a entrada do modelo). */
async function personMask(img: HTMLImageElement): Promise<HTMLCanvasElement> {
  const c = document.createElement("canvas");
  c.width = MASK;
  c.height = MASK;
  const ctx = c.getContext("2d", { willReadFrequently: true });
  if (!ctx) throw new Error(t("Não foi possível recortar o fundo."));
  ctx.drawImage(img, 0, 0, MASK, MASK);
  const mask = await commands.personMask(rgbFromRgba(ctx.getImageData(0, 0, MASK, MASK).data));
  ctx.putImageData(new ImageData(alphaFromMask(mask), MASK, MASK), 0, 0);
  return c;
}

export function StickerMaker({
  chat,
  replyTo,
  replyChat,
  onClose,
  onSent,
}: {
  chat: string;
  replyTo: string | null;
  replyChat: string | null;
  onClose: () => void;
  onSent: () => void;
}) {
  const [src, setSrc] = useState<PreparedMedia | null>(null);
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [text, setText] = useState("");
  const [cut, setCut] = useState(false);
  const [mask, setMask] = useState<HTMLCanvasElement | null>(null);
  const [cutting, setCutting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const drag = useRef<{ x: number; y: number } | null>(null);
  // Som opcional: "rec" gravando, "ready" gravado (dá para ouvir, refazer ou tirar).
  const cap = useRef<VoiceCapture | null>(null);
  const [sound, setSound] = useState<"none" | "rec" | "ready">("none");
  const [soundSecs, setSoundSecs] = useState(0);
  const [hearing, setHearing] = useState(false);
  // Emojis gravados na figurinha (0.1.14): acham a figurinha na busca, aqui e no celular.
  const [tags, setTags] = useState("");

  const dropSound = async () => {
    const c = cap.current;
    cap.current = null;
    setSound("none");
    setSoundSecs(0);
    setHearing(false);
    if (c) {
      await c.stop().catch(() => {});
      await commands.voiceCancel().catch(() => {});
    }
  };
  const startSound = async () => {
    await dropSound();
    setError(null);
    const c = new VoiceCapture();
    try {
      await c.start();
    } catch (e) {
      await c.stop().catch(() => {});
      await commands.voiceCancel().catch(() => {});
      setError(errorText(e));
      return;
    }
    cap.current = c;
    setSound("rec");
    setSoundSecs(0);
  };
  const stopSound = () => {
    cap.current?.pause();
    setSound("ready");
  };
  // Relógio da gravação; para sozinho no limite.
  useEffect(() => {
    if (sound !== "rec") return;
    const started = Date.now();
    const id = window.setInterval(() => {
      const s = Math.floor((Date.now() - started) / 1000);
      setSoundSecs(s);
      if (s >= STICKER_SOUND_MAX) stopSound();
    }, 250);
    return () => window.clearInterval(id);
  }, [sound]);
  // Fechou sem enviar: a gravação é descartada.
  useEffect(
    () => () => {
      const c = cap.current;
      cap.current = null;
      if (c) void c.stop().catch(() => {}).then(() => commands.voiceCancel().catch(() => {}));
    },
    [],
  );

  // Escolhe a imagem logo ao abrir.
  useEffect(() => {
    let alive = true;
    void commands
      .pickFiles("images")
      .then(async (paths) => {
        const p = paths[0];
        if (!p) return alive && onClose();
        const prepared = await commands.prepareMedia(p);
        if (prepared.kind !== "image") {
          void commands.discardPrepared(prepared.file).catch(() => {});
          throw new Error(t("Escolha uma imagem (JPG, PNG ou WebP)."));
        }
        if (!alive) return void commands.discardPrepared(prepared.file).catch(() => {});
        setSrc(prepared);
        const i = new Image();
        i.crossOrigin = "anonymous";
        i.onload = () => alive && setImg(i);
        i.onerror = () => alive && setError(t("Não foi possível abrir a imagem."));
        i.src = prepared.url;
      })
      .catch((e: unknown) => alive && setError(errorText(e)));
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(() => () => {
    if (src) void commands.discardPrepared(src.file).catch(() => {});
  }, [src]);

  // Recortar o fundo: a máscara é calculada uma vez por imagem.
  useEffect(() => {
    if (!cut || !img || mask) return;
    let alive = true;
    setCutting(true);
    setError(null);
    void personMask(img)
      .then((m) => alive && setMask(m))
      .catch((e: unknown) => {
        if (!alive) return;
        setCut(false);
        setError(errorText(e));
      })
      .finally(() => alive && setCutting(false));
    return () => {
      alive = false;
    };
  }, [cut, img, mask]);

  // Desenha: a imagem cobre o quadrado (com aproximação e deslocamento) e o texto vai embaixo, com contorno.
  useEffect(() => {
    const c = canvas.current;
    const ctx = c?.getContext("2d");
    if (!c || !ctx || !img) return;
    ctx.clearRect(0, 0, SIZE, SIZE);
    const k = (SIZE / Math.min(img.naturalWidth, img.naturalHeight)) * zoom;
    const w = img.naturalWidth * k;
    const h = img.naturalHeight * k;
    const x = (SIZE - w) / 2 + pan.x;
    const y = (SIZE - h) / 2 + pan.y;
    ctx.drawImage(img, x, y, w, h);
    if (cut && mask) {
      // Só fica o que a máscara marca como pessoa (ampliada com suavização, na mesma posição da foto).
      ctx.globalCompositeOperation = "destination-in";
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(mask, x, y, w, h);
      ctx.globalCompositeOperation = "source-over";
    }
    const line = text.trim();
    if (line) {
      ctx.font = "bold 64px 'Segoe UI', sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "bottom";
      ctx.lineJoin = "round";
      ctx.lineWidth = 12;
      ctx.strokeStyle = "#000";
      ctx.fillStyle = "#fff";
      ctx.strokeText(line, SIZE / 2, SIZE - 24, SIZE - 32);
      ctx.fillText(line, SIZE / 2, SIZE - 24, SIZE - 32);
    }
  }, [img, zoom, pan, text, cut, mask]);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, onClose]);

  async function send() {
    const c = canvas.current;
    if (!c) return;
    setBusy(true);
    setError(null);
    try {
      let blob: Blob | null = null;
      for (const q of [0.9, 0.75, 0.6, 0.45, 0.3]) {
        blob = await toWebp(c, q);
        if (blob && blob.size <= MAX_BYTES) break;
      }
      if (!blob || blob.type !== "image/webp" || blob.size > MAX_BYTES) throw new Error(t("A figurinha ficou grande demais. Tente outra imagem."));
      const bytes = Array.from(new Uint8Array(await blob.arrayBuffer()));
      const withAudio = sound === "ready" && cap.current != null;
      if (withAudio) {
        // Todo o áudio chega ao núcleo antes de enviar; o microfone fecha.
        await cap.current!.stop();
        cap.current = null;
      }
      await commands.sendNewSticker(chat, bytes, replyTo, replyChat, withAudio, emojisIn(tags));
      setSound("none");
      onSent();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }

  return (
    <div role="dialog" aria-label={t("Criar figurinha")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex w-full max-w-sm flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{t("Criar figurinha")}</h2>
          <button type="button" aria-label={t("Fechar")} className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2" onClick={onClose} disabled={busy}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <canvas
          ref={canvas}
          width={SIZE}
          height={SIZE}
          aria-label={t("Prévia da figurinha (arraste para posicionar)")}
          className="aspect-square w-full cursor-grab rounded-xl bg-[repeating-conic-gradient(#ddd_0_25%,#fff_0_50%)] bg-[length:24px_24px] active:cursor-grabbing"
          onPointerDown={(e) => {
            e.currentTarget.setPointerCapture(e.pointerId);
            drag.current = { x: e.clientX, y: e.clientY };
          }}
          onPointerMove={(e) => {
            const d = drag.current;
            if (!d) return;
            const scale = SIZE / e.currentTarget.clientWidth;
            setPan((p) => ({ x: p.x + (e.clientX - d.x) * scale, y: p.y + (e.clientY - d.y) * scale }));
            drag.current = { x: e.clientX, y: e.clientY };
          }}
          onPointerUp={() => (drag.current = null)}
          onWheel={(e) => setZoom((z) => Math.min(4, Math.max(1, z * (e.deltaY < 0 ? 1.1 : 0.9))))}
        />
        <label className="flex items-center gap-2 text-xs text-muted">
          {t("Aproximar")}
          <input type="range" min={1} max={4} step={0.05} value={zoom} onChange={(e) => setZoom(Number(e.target.value))} className="flex-1" />
        </label>
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={cut} disabled={!img || cutting || busy} onChange={(e) => setCut(e.target.checked)} />
          <span>{cutting ? t("Recortando o fundo…") : t("Recortar o fundo (deixar só a pessoa)")}</span>
        </label>
        <input
          maxLength={40}
          placeholder={t("Texto (opcional)")}
          aria-label={t("Texto da figurinha")}
          className="rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent"
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
        <input
          aria-label={t("Emojis da figurinha (para achar depois)")}
          placeholder={t("Emojis da figurinha (até 3, para achar depois)")}
          className="rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent"
          value={tags}
          onChange={(e) => setTags(emojisIn(e.target.value).join(""))}
        />
        <div className="flex items-center gap-2 rounded-lg bg-surface-2 px-3 py-2">
          <Icon name="volume" size={18} className="shrink-0 text-muted" />
          {sound === "none" && (
            <>
              <span className="flex-1 text-xs text-muted">{t("Som (opcional, até 15 s)")}</span>
              <button type="button" disabled={busy} className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs font-medium hover:bg-surface" onClick={() => void startSound()}>
                <Icon name="mic" size={14} /> {t("Gravar som")}
              </button>
            </>
          )}
          {sound === "rec" && (
            <>
              <span className="flex flex-1 items-center gap-2 text-xs">
                <span className="h-2 w-2 animate-pulse rounded-full bg-danger" aria-hidden />
                {t("Gravando…")} {soundSecs}s / {STICKER_SOUND_MAX}s
              </span>
              <button type="button" className="rounded-lg bg-accent px-2 py-1 text-xs font-medium text-on-accent" onClick={stopSound}>
                {t("Parar")}
              </button>
            </>
          )}
          {sound === "ready" && (
            <>
              <span className="flex-1 text-xs">{t("Som gravado")} · {soundSecs}s</span>
              {cap.current?.canPreview && (
                <button
                  type="button"
                  disabled={busy}
                  className="rounded-lg px-2 py-1 text-xs hover:bg-surface"
                  onClick={() => {
                    if (hearing) {
                      cap.current?.stopPreview();
                      setHearing(false);
                    } else {
                      setHearing(true);
                      cap.current?.preview(() => setHearing(false));
                    }
                  }}
                >
                  {hearing ? t("Parar") : t("Ouvir")}
                </button>
              )}
              <button type="button" disabled={busy} className="rounded-lg px-2 py-1 text-xs text-danger hover:bg-surface" onClick={() => void dropSound()}>
                {t("Tirar")}
              </button>
            </>
          )}
        </div>
        {error && <p className="m-0 text-danger">{error}</p>}
        <div className="flex justify-end gap-2">
          <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={onClose} disabled={busy}>
            {t("Cancelar")}
          </button>
          <button type="button" disabled={busy || !img || cutting || sound === "rec"} className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50" onClick={() => void send()}>
            <Icon name="send" size={16} /> {t("Enviar figurinha")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Os emojis de um texto (até 3), na ordem, sem o resto. */
export function emojisIn(text: string): string[] {
  return (text.match(/\p{Extended_Pictographic}(?:\uFE0F|\u200D\p{Extended_Pictographic}|[\u{1F3FB}-\u{1F3FF}])*/gu) ?? []).slice(0, 3);
}
