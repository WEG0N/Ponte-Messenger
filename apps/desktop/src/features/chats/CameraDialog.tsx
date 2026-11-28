// Câmera do PC (D14): tirar foto ou gravar vídeo pela webcam. O resultado vai para a prévia de envio, como um
// arquivo escolhido. Vídeo só quando o WebView2 grava MP4 (o formato que o celular toca), até 1 minuto.
import { useEffect, useRef, useState } from "react";
import { commands, type PreparedMedia } from "../../lib/ipc/bindings";
import { formatClock } from "../../lib/format";
import { Icon } from "../../ui/Icon";
import { errorText, t } from "../../lib/i18n";

const VIDEO_MAX_MS = 60_000;
const MP4 = ["video/mp4;codecs=avc1.42E01E,mp4a.40.2", "video/mp4;codecs=avc1,opus", "video/mp4"];

/** Formato MP4 que o WebView2 grava, se algum. */
function mp4Type(): string | null {
  if (typeof MediaRecorder === "undefined") return null;
  return MP4.find((m) => MediaRecorder.isTypeSupported(m)) ?? null;
}

function deniedText(e: unknown): string {
  const s = String(e);
  return s.includes("NotAllowed") || s.includes("Permission")
    ? t("Sem acesso à câmera. Permita o uso da câmera para continuar.")
    : s.includes("NotFound")
      ? t("Nenhuma câmera encontrada.")
      : errorText(e);
}

export function CameraDialog({ onClose, onCaptured }: { onClose: () => void; onCaptured: (p: PreparedMedia) => void }) {
  const video = useRef<HTMLVideoElement>(null);
  const stream = useRef<MediaStream | null>(null);
  const recorder = useRef<MediaRecorder | null>(null);
  const [ready, setReady] = useState(false);
  const [since, setSince] = useState<number | null>(null);
  const [now, setNow] = useState(Date.now());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const videoType = mp4Type();

  useEffect(() => {
    let alive = true;
    void navigator.mediaDevices
      .getUserMedia({ video: { width: { ideal: 1280 }, height: { ideal: 720 } } })
      .then((s) => {
        if (!alive) return s.getTracks().forEach((tr) => tr.stop());
        stream.current = s;
        if (video.current) {
          video.current.srcObject = s;
          void video.current.play().catch(() => {});
        }
        setReady(true);
      })
      .catch((e: unknown) => alive && setError(deniedText(e)));
    return () => {
      alive = false;
      recorder.current?.state === "recording" && recorder.current.stop();
      stream.current?.getTracks().forEach((tr) => tr.stop());
    };
  }, []);

  useEffect(() => {
    if (since == null) return;
    const h = window.setInterval(() => {
      setNow(Date.now());
      if (Date.now() - since >= VIDEO_MAX_MS) recorder.current?.stop();
    }, 200);
    return () => window.clearInterval(h);
  }, [since]);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && since == null && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, since, onClose]);

  async function finish(blob: Blob, name: string) {
    setBusy(true);
    try {
      const bytes = Array.from(new Uint8Array(await blob.arrayBuffer()));
      onCaptured(await commands.prepareMediaBytes(name, bytes));
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }

  function photo() {
    const v = video.current;
    if (!v || !v.videoWidth) return;
    const c = document.createElement("canvas");
    c.width = v.videoWidth;
    c.height = v.videoHeight;
    c.getContext("2d")?.drawImage(v, 0, 0);
    c.toBlob((b) => b && void finish(b, "foto.jpg"), "image/jpeg", 0.9);
  }

  async function record() {
    if (!videoType || !stream.current) return;
    setError(null);
    let audio: MediaStream | null = null;
    try {
      audio = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true } });
    } catch {
      audio = null; // sem microfone, grava sem som
    }
    const tracks = [...stream.current.getVideoTracks(), ...(audio?.getAudioTracks() ?? [])];
    const chunks: Blob[] = [];
    const r = new MediaRecorder(new MediaStream(tracks), { mimeType: videoType, videoBitsPerSecond: 1_500_000 });
    r.ondataavailable = (e) => e.data.size > 0 && chunks.push(e.data);
    r.onstop = () => {
      audio?.getTracks().forEach((tr) => tr.stop());
      setSince(null);
      void finish(new Blob(chunks, { type: "video/mp4" }), "video.mp4");
    };
    recorder.current = r;
    r.start(1000);
    setSince(Date.now());
    setNow(Date.now());
  }

  return (
    <div role="dialog" aria-label={t("Câmera")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-6">
      <div className="flex w-full max-w-2xl flex-col gap-3 rounded-2xl bg-[#101614] p-4 text-white shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{t("Câmera")}</h2>
          <button type="button" aria-label={t("Fechar")} className="flex h-8 w-8 items-center justify-center rounded-lg hover:bg-white/10 disabled:opacity-50" onClick={onClose} disabled={busy || since != null}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <div className="relative flex aspect-video items-center justify-center overflow-hidden rounded-xl bg-black">
          <video ref={video} muted playsInline className="h-full w-full -scale-x-100 object-contain" />
          {!ready && !error && <span className="absolute text-sm text-white/70">{t("Abrindo a câmera…")}</span>}
          {since != null && (
            <span className="absolute left-3 top-3 flex items-center gap-1.5 rounded-full bg-danger/90 px-2.5 py-1 text-xs font-semibold tabular-nums" role="status" aria-live="polite">
              <span className="h-2 w-2 animate-pulse rounded-full bg-white" />
              {formatClock((now - since) / 1000)} / {formatClock(VIDEO_MAX_MS / 1000)}
            </span>
          )}
        </div>
        {error && <p className="m-0 text-sm text-danger" role="alert">{error}</p>}
        <div className="flex items-center justify-center gap-3">
          {since == null ? (
            <>
              <button type="button" disabled={!ready || busy} className="inline-flex items-center gap-2 rounded-full bg-white px-5 py-2.5 font-medium text-[#101614] disabled:opacity-40" onClick={photo}>
                {busy ? <span className="h-4 w-4 animate-spin rounded-full border-2 border-current border-t-transparent" /> : <Icon name="camera" size={18} />}
                {t("Tirar foto")}
              </button>
              {videoType && (
                <button type="button" disabled={!ready || busy} className="inline-flex items-center gap-2 rounded-full bg-white/15 px-5 py-2.5 font-medium hover:bg-white/25 disabled:opacity-40" onClick={() => void record()}>
                  <Icon name="video" size={18} /> {t("Gravar vídeo")}
                </button>
              )}
            </>
          ) : (
            <button type="button" className="inline-flex items-center gap-2 rounded-full bg-danger px-5 py-2.5 font-medium" onClick={() => recorder.current?.stop()}>
              <span className="h-3 w-3 rounded-sm bg-white" /> {t("Parar")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
