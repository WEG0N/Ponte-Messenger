// Prévia antes de enviar (D01, D03, D05): mostra os arquivos escolhidos, gera miniatura e dimensões na interface
// (canvas) e envia pela fila de saída. A legenda vai na primeira mídia.
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { commands, type MessageView, type PreparedMedia } from "../../lib/ipc/bindings";
import { formatSize } from "../../lib/format";
import { Icon } from "../../ui/Icon";
import { errorText, t } from "../../lib/i18n";
import { useMentionPicker } from "./MentionPicker";
import { savedQuality, saveQuality, shrinkPhoto, type PhotoQuality } from "../../lib/photoQuality";

const ImageEditor = lazy(() => import("./ImageEditor").then((m) => ({ default: m.ImageEditor })));
const VideoTrim = lazy(() => import("./VideoTrim").then((m) => ({ default: m.VideoTrim })));

type Meta = { thumbnail: string | null; width: number | null; height: number | null; duration: number | null };

const THUMB = 96;

function drawThumb(src: CanvasImageSource, w: number, h: number): string | null {
  if (!w || !h) return null;
  const k = Math.min(1, THUMB / Math.max(w, h));
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(w * k));
  c.height = Math.max(1, Math.round(h * k));
  const ctx = c.getContext("2d");
  if (!ctx) return null;
  ctx.drawImage(src, 0, 0, c.width, c.height);
  try {
    return c.toDataURL("image/jpeg", 0.6);
  } catch {
    return null;
  }
}

/** Lê dimensões, duração e miniatura do arquivo preparado (servido cifrado pelo núcleo). */
export function readMeta(p: PreparedMedia): Promise<Meta> {
  const none: Meta = { thumbnail: null, width: null, height: null, duration: null };
  return new Promise((resolve) => {
    if (p.kind === "image") {
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () =>
        resolve({ thumbnail: drawThumb(img, img.naturalWidth, img.naturalHeight), width: img.naturalWidth, height: img.naturalHeight, duration: null });
      img.onerror = () => resolve(none);
      img.src = p.url;
    } else if (p.kind === "video" || p.kind === "audio") {
      const v = document.createElement(p.kind === "video" ? "video" : "audio") as HTMLVideoElement;
      v.crossOrigin = "anonymous";
      v.muted = true;
      v.preload = "metadata";
      const done = (thumb: string | null) =>
        resolve({
          thumbnail: thumb,
          width: p.kind === "video" ? v.videoWidth || null : null,
          height: p.kind === "video" ? v.videoHeight || null : null,
          duration: Number.isFinite(v.duration) ? Math.round(v.duration) : null,
        });
      v.onloadedmetadata = () => {
        if (p.kind !== "video") return done(null);
        v.currentTime = Math.min(0.5, (v.duration || 1) / 2);
      };
      v.onseeked = () => done(drawThumb(v, v.videoWidth, v.videoHeight));
      v.onerror = () => resolve(none);
      v.src = p.url;
    } else {
      resolve(none);
    }
  });
}

export function AttachmentDialog({
  chat,
  items: initial,
  replyTo,
  replyChat = null,
  onClose,
  onSent,
}: {
  chat: string;
  items: PreparedMedia[];
  replyTo: MessageView | null;
  replyChat?: string | null;
  onClose: () => void;
  onSent: () => void;
}) {
  const [caption, setCaption] = useState("");
  // Editor (D13): a foto editada entra no lugar da original.
  const [items, setItems] = useState(initial);
  // Menções na legenda (C10), como no campo de mensagem.
  const input = useRef<HTMLInputElement>(null);
  const mention = useMentionPicker(chat, chat.endsWith("@g.us"), caption, (text, caret) => {
    setCaption(text);
    requestAnimationFrame(() => {
      input.current?.focus();
      input.current?.setSelectionRange(caret, caret);
    });
  });
  // Visualização única (C16): só para uma foto ou um vídeo sozinho.
  const canViewOnce = items.length === 1 && (items[0]?.kind === "image" || items[0]?.kind === "video");
  const [viewOnce, setViewOnce] = useState(false);
  // Qualidade das fotos (D01): "Padrão" (até 1600 px) ou "HD" (até 4096 px), lembrada neste computador.
  const hasPhotos = items.some((it) => it.kind === "image" && !it.gif);
  const [quality, setQuality] = useState<PhotoQuality>(savedQuality);
  const [current, setCurrent] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const p = items[current]!;
  const [editing, setEditing] = useState(false);
  // Cortar vídeo (0.1.14). Os arquivos trocados (antes da edição ou do corte) são descartados ao fechar.
  const [trimming, setTrimming] = useState(false);
  const replaced = useRef<string[]>([]);
  const replace = (np: PreparedMedia) =>
    setItems((l) =>
      l.map((x, i) => {
        if (i !== current) return x;
        replaced.current.push(x.file);
        return np;
      }),
    );
  const dropReplaced = () => {
    for (const f of replaced.current) void commands.discardPrepared(f).catch(() => {});
    replaced.current = [];
  };

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && !mention.open && cancel();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  });

  function cancel() {
    for (const it of items) void commands.discardPrepared(it.file).catch(() => {});
    dropReplaced();
    onClose();
  }

  async function send() {
    setBusy(true);
    setError(null);
    try {
      // Duas ou mais fotos e vídeos vão como álbum (D02); sem conexão para abrir o álbum, vão soltos.
      const images = items.filter((it) => it.kind === "image" && !it.gif).length;
      const videos = items.filter((it) => it.kind === "video" && !it.gif).length;
      const album =
        !(canViewOnce && viewOnce) && images + videos >= 2 && images + videos === items.length
          ? await commands.startAlbum(chat, images, videos).catch(() => null)
          : null;
      for (const [i, original] of items.entries()) {
        const it = await shrinkPhoto(original, quality);
        const m = await readMeta(it);
        await commands.sendMedia(
          chat,
          it,
          i === 0 && caption.trim() ? caption.trim() : null,
          i === 0 ? (replyTo?.id ?? null) : null,
          i === 0 ? replyChat : null,
          { thumbnail: m.thumbnail, width: m.width, height: m.height, duration_secs: m.duration, view_once: canViewOnce && viewOnce, album },
        );
      }
      dropReplaced();
      onSent();
      onClose();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }

  return (
    <div role="dialog" aria-label={t("Enviar arquivos")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex max-h-full w-full max-w-xl flex-col gap-4 rounded-2xl bg-surface p-5 shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{items.length > 1 ? t("Enviar {0} arquivos", { 0: items.length }) : t("Enviar arquivo")}</h2>
          <button type="button" aria-label={t("Cancelar")} className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2" onClick={cancel} disabled={busy}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <div className="flex min-h-[220px] items-center justify-center overflow-hidden rounded-xl bg-chat">
          {p.kind === "image" ? (
            <span className="relative">
              <img src={p.url} alt="" className="max-h-[50vh] max-w-full object-contain" />
              {!busy && (
                <button type="button" className="absolute right-2 top-2 flex items-center gap-1 rounded-full bg-black/60 px-3 py-1.5 text-xs font-medium text-white hover:bg-black/75" onClick={() => setEditing(true)}>
                  <Icon name="edit" size={14} /> {t("Editar")}
                </button>
              )}
            </span>
          ) : p.kind === "video" && trimming ? (
            <Suspense fallback={null}>
              <VideoTrim
                key={p.file}
                media={p}
                onCancel={() => setTrimming(false)}
                onDone={(np) => {
                  replace(np);
                  setTrimming(false);
                }}
              />
            </Suspense>
          ) : p.kind === "video" ? (
            <span className="relative">
              <video src={p.url} controls className="max-h-[50vh] max-w-full" />
              {!busy && !p.gif && (
                <button type="button" className="absolute right-2 top-2 flex items-center gap-1 rounded-full bg-black/60 px-3 py-1.5 text-xs font-medium text-white hover:bg-black/75" onClick={() => setTrimming(true)}>
                  <Icon name="scissors" size={14} /> {t("Cortar")}
                </button>
              )}
            </span>
          ) : p.kind === "audio" ? (
            <audio src={p.url} controls />
          ) : (
            <div className="flex items-center gap-3 rounded-xl bg-surface p-4">
              <span className="flex h-12 w-10 items-center justify-center rounded-md bg-accent text-[10px] font-bold text-on-accent">
                {(p.name.split(".").pop() ?? "ARQ").slice(0, 5).toUpperCase()}
              </span>
              <span>
                <span className="block font-medium">{p.name}</span>
                <span className="block text-sm text-muted">{formatSize(p.size)}</span>
              </span>
            </div>
          )}
        </div>
        {items.length > 1 && (
          <div className="flex gap-2 overflow-x-auto">
            {items.map((it, i) => (
              <button
                key={it.file}
                type="button"
                className={`shrink-0 rounded-lg border px-2 py-1 text-xs ${i === current ? "border-accent bg-accent-soft" : "border-border"}`}
                onClick={() => {
                  setCurrent(i);
                  setTrimming(false);
                }}
              >
                {it.name}
              </button>
            ))}
          </div>
        )}
        {canViewOnce && (
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={viewOnce} onChange={(e) => setViewOnce(e.target.checked)} />
            <span>
              {t("Visualização única")}
              <span className="block text-xs text-muted">{t("Quem receber pode abrir uma vez só; depois some.")}</span>
            </span>
          </label>
        )}
        {hasPhotos && (
          <div className="flex items-center gap-3 text-sm" role="radiogroup" aria-label={t("Qualidade da foto")}>
            <span className="text-muted">{t("Qualidade da foto")}</span>
            {(
              [
                ["standard", t("Padrão"), t("Até 1600 px: leve e rápida")],
                ["hd", t("HD"), t("Até 4096 px: mais detalhes, arquivo maior")],
              ] as const
            ).map(([q, label, hint]) => (
              <button
                key={q}
                type="button"
                role="radio"
                aria-checked={quality === q}
                title={hint}
                className={`rounded-full border px-3 py-1 ${quality === q ? "border-accent bg-accent-soft font-medium" : "border-border hover:bg-surface-2"}`}
                onClick={() => {
                  setQuality(q);
                  saveQuality(q);
                }}
              >
                {label}
              </button>
            ))}
          </div>
        )}
        <div className="relative flex items-end gap-2">
          {mention.list}
          <input
            ref={input}
            type="text"
            autoFocus
            placeholder={t("Legenda (opcional)")}
            aria-label={t("Legenda")}
            className="flex-1 rounded-xl border border-border bg-surface-2 px-3 py-2 text-sm outline-none focus:border-accent"
            value={caption}
            onChange={(e) => {
              setCaption(e.target.value);
              mention.moved(e.target.selectionStart ?? e.target.value.length, true);
            }}
            onSelect={(e) => mention.moved(e.currentTarget.selectionStart ?? 0)}
            onKeyDown={(e) => {
              if (mention.keyDown(e)) return;
              if (e.key === "Enter" && !busy) void send();
            }}
          />
          <button
            type="button"
            aria-label={t("Enviar")}
            className="flex h-10 w-10 items-center justify-center rounded-full bg-accent text-on-accent hover:bg-accent-strong disabled:opacity-50"
            disabled={busy}
            onClick={() => void send()}
          >
            {busy ? <span className="h-5 w-5 animate-spin rounded-full border-2 border-current border-t-transparent" /> : <Icon name="send" size={18} />}
          </button>
        </div>
        {error && <p className="m-0 text-sm text-danger">{error}</p>}
      </div>
      {editing && (
        <Suspense fallback={null}>
        <ImageEditor
          media={p}
          onClose={() => setEditing(false)}
          onDone={(np) => {
            replace(np);
            setEditing(false);
          }}
        />
        </Suspense>
      )}
    </div>
  );
}
