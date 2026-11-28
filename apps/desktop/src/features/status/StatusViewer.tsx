// Visualizador de status (I02–I04, I07): barras de progresso, avança sozinho, pausa, anterior/próximo. Nos status
// dos outros: marca como visto, responder e reações rápidas; nos meus: quem viu e apagar.
import { useCallback, useEffect, useRef, useState } from "react";
import { commands, type StatusItem } from "../../lib/ipc/bindings";
import { formatChatTime } from "../../lib/format";
import { argbToCss, fontCss, itemDurationMs, startIndex } from "../../lib/statusLook";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { RichText } from "../chats/RichText";
import { errorText, t } from "../../lib/i18n";

/** Vídeo e voz marcam o próprio tempo (o status passa quando terminam). */
const timedByMedia = (k: string) => k === "video" || k === "voice_note" || k === "audio";

const STATUS_CHAT = "status@broadcast";
const QUICK = ["😍", "😂", "😮", "😢", "👏", "🔥"];

export function StatusViewer({
  jid,
  name,
  items,
  mine,
  muted = false,
  onClose,
  onDone,
}: {
  jid: string;
  name: string;
  items: StatusItem[];
  mine: boolean;
  muted?: boolean;
  onClose: () => void;
  /** Acabaram os status desta pessoa (passa para a próxima). */
  onDone: () => void;
}) {
  const [idx, setIdx] = useState(() => (mine ? 0 : startIndex(items)));
  const [elapsed, setElapsed] = useState(0);
  const [paused, setPaused] = useState(false);
  const [url, setUrl] = useState<string | null>(null);
  const [reply, setReply] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const [viewers, setViewers] = useState<string[] | null>(null);
  const [showViewers, setShowViewers] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const video = useRef<HTMLVideoElement>(null);
  const item = items[Math.min(idx, items.length - 1)];
  const duration = item ? itemDurationMs(item) : 6000;
  const hold = paused || reply.length > 0 || showViewers || confirmDelete;

  const next = useCallback(() => {
    setElapsed(0);
    setUrl(null);
    if (idx + 1 < items.length) setIdx(idx + 1);
    else onDone();
  }, [idx, items.length, onDone]);
  const prev = () => {
    setElapsed(0);
    setUrl(null);
    setIdx((i) => Math.max(0, i - 1));
  };

  // Marca como visto ao aparecer (I03) e carrega a mídia.
  useEffect(() => {
    if (!item) return;
    setNote(null);
    if (!mine && !item.viewed) void commands.viewStatus(item.message.id).catch(() => {});
    if (item.message.media) {
      void commands
        .mediaUrl(STATUS_CHAT, item.message.id)
        .then(setUrl)
        .catch((e: unknown) => setNote(errorText(e)));
    }
    if (mine) {
      setViewers(null);
      void commands
        .statusViewers(item.message.id)
        .then((v) => setViewers(v.names))
        .catch(() => setViewers([]));
    }
  }, [item, mine]);

  // Relógio do progresso (o vídeo marca o próprio tempo).
  useEffect(() => {
    if (!item || hold || timedByMedia(item.message.kind)) return;
    const t0 = performance.now() - elapsed;
    let raf = 0;
    const tick = (t: number) => {
      const e = t - t0;
      if (e >= duration) {
        next();
        return;
      }
      setElapsed(e);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [item, hold, duration, next]);

  useEffect(() => {
    const v = video.current;
    if (!v) return;
    if (hold) v.pause();
    else void v.play().catch(() => {});
  }, [hold, url]);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement)?.tagName === "INPUT") {
        if (e.key === "Escape") setReply("");
        return;
      }
      if (e.key === "Escape") onClose();
      else if (e.key === "ArrowRight") next();
      else if (e.key === "ArrowLeft") prev();
      else if (e.key === " ") {
        e.preventDefault();
        setPaused((p) => !p);
      }
    };
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  }, [next, onClose]);

  if (!item) return null;
  const m = item.message;
  const progress = timedByMedia(m.kind) ? elapsed : Math.min(1, elapsed / duration) * duration;

  async function sendReply() {
    const text = reply.trim();
    if (!text) return;
    try {
      await commands.replyStatus(m.id, text);
      setReply("");
      setNote(t("Resposta enviada na conversa."));
    } catch (e) {
      setNote(errorText(e));
    }
  }

  return (
    <div className="relative flex h-full flex-col bg-[#101614] text-white" role="dialog" aria-label={t("Status de {0}", { 0: name })}>
      {/* Barras de progresso */}
      <div className="flex gap-1 px-4 pt-3">
        {items.map((_, i) => (
          <span key={i} className="h-[3px] flex-1 overflow-hidden rounded-full bg-white/30">
            <span className="block h-full bg-white" style={{ width: i < idx ? "100%" : i === idx ? `${(progress / duration) * 100}%` : "0%" }} />
          </span>
        ))}
      </div>
      <header className="flex items-center gap-3 px-4 py-3">
        <Avatar id={jid} name={name} size={40} />
        <div className="min-w-0 flex-1">
          <div className="truncate font-medium">{mine ? t("Meu status") : name}</div>
          <div className="text-xs text-white/70">{formatChatTime(m.ts_ms)}</div>
        </div>
        <button type="button" aria-label={hold ? t("Continuar") : t("Pausar")} title={hold ? t("Continuar (espaço)") : t("Pausar (espaço)")} className="flex h-9 w-9 items-center justify-center rounded-full hover:bg-white/10" onClick={() => setPaused((p) => !p)}>
          {hold ? <Icon name="send" size={18} /> : <span className="flex gap-1"><span className="h-3.5 w-1 rounded bg-white" /><span className="h-3.5 w-1 rounded bg-white" /></span>}
        </button>
        {!mine && (
          <button
            type="button"
            className="rounded-lg px-2 py-1 text-xs hover:bg-white/10"
            onClick={() => void commands.muteStatus(jid, !muted).then(() => setNote(muted ? t("Status reativados.") : t("Status silenciados.")), (e: unknown) => setNote(errorText(e)))}
          >
            {muted ? t("Reativar") : t("Silenciar")}
          </button>
        )}
        {mine && (
          <button type="button" aria-label={t("Apagar status")} title={t("Apagar status")} className="flex h-9 w-9 items-center justify-center rounded-full hover:bg-white/10" onClick={() => setConfirmDelete(true)}>
            <Icon name="trash" size={18} />
          </button>
        )}
        <button type="button" aria-label={t("Fechar")} title={t("Fechar (Esc)")} className="flex h-9 w-9 items-center justify-center rounded-full hover:bg-white/10" onClick={onClose}>
          <Icon name="close" size={20} />
        </button>
      </header>

      {/* Conteúdo; clicar à esquerda volta, à direita avança */}
      <div className="relative flex min-h-0 flex-1 items-center justify-center px-6">
        {m.kind === "text" || !m.media ? (
          <div className="flex h-full w-full max-w-[560px] items-center justify-center rounded-2xl p-8 text-center text-2xl leading-snug" style={{ background: argbToCss(item.background), fontFamily: fontCss(item.font) }}>
            <div className="max-h-full overflow-y-auto whitespace-pre-wrap break-words">{m.body ? <RichText text={m.body} /> : (m.placeholder ?? t("Status"))}</div>
          </div>
        ) : m.kind === "voice_note" || m.kind === "audio" ? (
          <div className="flex h-full w-full max-w-[560px] flex-col items-center justify-center gap-4 rounded-2xl p-8 text-white" style={{ background: argbToCss(item.background) }}>
            <span className="flex h-24 w-24 items-center justify-center rounded-full bg-white/15">
              <Icon name="mic" size={40} />
            </span>
            {url && <audio src={url} autoPlay onTimeUpdate={(e) => setElapsed(e.currentTarget.currentTime * 1000)} onEnded={next} />}
          </div>
        ) : m.kind === "video" ? (
          url && (
            <video
              ref={video}
              src={url}
              autoPlay
              className="max-h-full max-w-full rounded-lg"
              onTimeUpdate={(e) => setElapsed(e.currentTarget.currentTime * 1000)}
              onEnded={next}
            />
          )
        ) : url ? (
          <img src={url} alt={t("Status")} className="max-h-full max-w-full rounded-lg object-contain" />
        ) : (
          m.media.thumbnail && <img src={m.media.thumbnail} alt="" className="max-h-full max-w-full blur-sm" />
        )}
        <button type="button" aria-label={t("Anterior")} className="absolute inset-y-0 left-0 w-1/4" onClick={prev} />
        <button type="button" aria-label={t("Próximo")} className="absolute inset-y-0 right-0 w-1/4" onClick={next} />
      </div>
      {m.media && m.body && <p className="m-0 px-6 pt-2 text-center text-sm">{m.body}</p>}

      <footer className="flex flex-col items-center gap-2 px-6 pb-5 pt-3">
        {note && <p className="m-0 text-xs text-white/80" role="status">{note}</p>}
        {mine ? (
          <div className="relative">
            <button type="button" className="flex items-center gap-1.5 rounded-full px-3 py-1.5 text-sm hover:bg-white/10" onClick={() => setShowViewers((v) => !v)}>
              <Icon name="check" size={16} /> {viewers == null ? "…" : viewers.length === 0 ? t("Ninguém viu ainda") : t("Visto por {0}", { 0: viewers.length })}
            </button>
            {showViewers && viewers && viewers.length > 0 && (
              <ul className="absolute bottom-full left-1/2 mb-2 max-h-64 w-64 -translate-x-1/2 list-none overflow-y-auto rounded-xl bg-surface p-2 text-sm text-text shadow-xl">
                {viewers.map((v) => (
                  <li key={v} className="truncate px-2 py-1">{v}</li>
                ))}
              </ul>
            )}
          </div>
        ) : (
          <>
            <div className="flex gap-1">
              {QUICK.map((e) => (
                <button key={e} type="button" aria-label={t("Reagir com {0}", { 0: e })} className="flex h-9 w-9 items-center justify-center rounded-full text-xl hover:bg-white/10" onClick={() => void commands.reactStatus(m.id, e).then(() => setNote(t("Você reagiu com {0}", { 0: e })), (err: unknown) => setNote(String(err)))}>
                  {e}
                </button>
              ))}
            </div>
            <form className="flex w-full max-w-[560px] items-center gap-2 rounded-full bg-white/10 py-1 pl-4 pr-1" onSubmit={(e) => (e.preventDefault(), void sendReply())}>
              <input value={reply} onChange={(e) => setReply(e.target.value)} placeholder={t("Responder…")} aria-label={t("Responder ao status")} className="min-w-0 flex-1 bg-transparent text-sm text-white outline-none placeholder:text-white/60" />
              <button type="submit" aria-label={t("Enviar resposta")} disabled={!reply.trim()} className="flex h-9 w-9 items-center justify-center rounded-full bg-accent text-on-accent disabled:opacity-40">
                <Icon name="send" size={17} />
              </button>
            </form>
          </>
        )}
      </footer>

      {confirmDelete && (
        <div className="absolute inset-0 z-10 flex items-center justify-center bg-black/60 p-6">
          <div className="flex w-full max-w-sm flex-col gap-3 rounded-2xl bg-surface p-5 text-sm text-text shadow-2xl">
            <p className="m-0 text-base font-medium">{t("Apagar este status?")}</p>
            <p className="m-0 text-muted">{t("Ele some para todos que o receberam.")}</p>
            <div className="flex justify-end gap-2">
              <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={() => setConfirmDelete(false)}>{t("Cancelar")}</button>
              <button
                type="button"
                className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white"
                onClick={() => {
                  setConfirmDelete(false);
                  void commands.deleteStatus(m.id).then(next, (e: unknown) => setNote(errorText(e)));
                }}
              >
                {t("Apagar")}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
