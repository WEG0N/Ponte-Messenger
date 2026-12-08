// Cortar vídeo antes de enviar (0.1.14): o trecho escolhido com dois controles sobre a prévia e a opção de tirar o
// som. O núcleo regrava o trecho (H.264 + AAC) neste computador e devolve um novo arquivo preparado.
import { useEffect, useRef, useState } from "react";
import { commands, type PreparedMedia } from "../../lib/ipc/bindings";
import { formatClock } from "../../lib/format";
import { errorText, t } from "../../lib/i18n";

/** Trecho mínimo (s). */
export const MIN_CLIP = 1;

/** Ajusta início e fim ao vídeo: dentro da duração, fim depois do início com ao menos `MIN_CLIP`. */
export function clampClip(start: number, end: number, duration: number): [number, number] {
  const d = Math.max(0, duration);
  if (d <= MIN_CLIP) return [0, d];
  const s = Math.min(Math.max(0, start), d - MIN_CLIP);
  const e = Math.min(d, Math.max(end, s + MIN_CLIP));
  return [s, e];
}

/** Vale a pena regravar? (Só se cortou algo ou tirou o som.) */
export function clipChanged(start: number, end: number, duration: number, mute: boolean): boolean {
  return mute || start > 0.05 || end < duration - 0.05;
}

export function VideoTrim({ media, onDone, onCancel }: { media: PreparedMedia; onDone: (p: PreparedMedia) => void; onCancel: () => void }) {
  const video = useRef<HTMLVideoElement>(null);
  const [duration, setDuration] = useState(0);
  const [[start, end], setClip] = useState<[number, number]>([0, 0]);
  const [mute, setMute] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // A prévia toca só o trecho escolhido.
  useEffect(() => {
    const v = video.current;
    if (!v) return;
    const loop = () => {
      if (v.currentTime >= end || v.currentTime < start - 0.2) v.currentTime = start;
    };
    v.addEventListener("timeupdate", loop);
    return () => v.removeEventListener("timeupdate", loop);
  }, [start, end]);

  const set = (s: number, e: number, seek: number) => {
    const c = clampClip(s, e, duration);
    setClip(c);
    if (video.current) video.current.currentTime = seek === 0 ? c[0] : Math.max(c[0], c[1] - 0.1);
  };

  const apply = () => {
    if (!clipChanged(start, end, duration, mute)) return onCancel();
    setBusy(true);
    setError(null);
    commands
      .trimPreparedVideo(media.file, media.name, Math.round(start * 1000), Math.round(end * 1000), mute)
      .then(onDone)
      .catch((e: unknown) => {
        setError(errorText(e));
        setBusy(false);
      });
  };

  return (
    <div className="flex w-full flex-col gap-3 p-3">
      <video
        ref={video}
        src={media.url}
        controls
        muted={mute}
        className="max-h-[40vh] max-w-full self-center"
        onLoadedMetadata={(e) => {
          const d = Number.isFinite(e.currentTarget.duration) ? e.currentTarget.duration : 0;
          setDuration(d);
          setClip([0, d]);
        }}
      />
      {duration > MIN_CLIP && (
        <div className="flex flex-col gap-1 text-xs">
          <label className="flex items-center gap-2">
            <span className="w-12 text-muted">{t("Início")}</span>
            <input type="range" className="flex-1" min={0} max={duration} step={0.1} value={start} disabled={busy} onChange={(e) => set(Number(e.target.value), end, 0)} />
            <span className="w-12 text-right tabular-nums">{formatClock(start)}</span>
          </label>
          <label className="flex items-center gap-2">
            <span className="w-12 text-muted">{t("Fim")}</span>
            <input type="range" className="flex-1" min={0} max={duration} step={0.1} value={end} disabled={busy} onChange={(e) => set(start, Number(e.target.value), 1)} />
            <span className="w-12 text-right tabular-nums">{formatClock(end)}</span>
          </label>
          <p className="m-0 text-muted">{t("Trecho de {0}", { 0: formatClock(end - start) })}</p>
        </div>
      )}
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={mute} disabled={busy} onChange={(e) => setMute(e.target.checked)} />
        {t("Tirar o som")}
      </label>
      {error && <p className="m-0 text-sm text-danger">{error}</p>}
      <div className="flex justify-end gap-2">
        <button type="button" className="rounded-lg px-3 py-1.5 text-sm hover:bg-surface-2" disabled={busy} onClick={onCancel}>
          {t("Cancelar")}
        </button>
        <button type="button" className="rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-on-accent disabled:opacity-50" disabled={busy || duration === 0} onClick={apply}>
          {busy ? t("Cortando…") : t("Aplicar")}
        </button>
      </div>
    </div>
  );
}
