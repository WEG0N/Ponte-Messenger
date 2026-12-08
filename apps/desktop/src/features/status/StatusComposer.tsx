// Publicar status (I05): texto sobre uma cor de fundo, ou foto/vídeo com legenda. Quem recebe segue a privacidade
// do status configurada no celular (o núcleo calcula e recusa se ela ainda não é conhecida).
import { useEffect, useRef, useState } from "react";
import { commands, type PreparedMedia } from "../../lib/ipc/bindings";
import { STATUS_COLORS, STATUS_FONTS, argbToCss } from "../../lib/statusLook";
import { Icon } from "../../ui/Icon";
import { readMeta } from "../chats/AttachmentDialog";
import { errorText, t } from "../../lib/i18n";
import { VoiceCapture } from "../../lib/voiceCapture";
import { formatClock } from "../../lib/format";

const MAX = 700;

export function StatusComposer({ mode, onDone, onCancel }: { mode: "text" | "media" | "voice"; onDone: () => void; onCancel: () => void }) {
  const [text, setText] = useState("");
  const [color, setColor] = useState(0);
  const [font, setFont] = useState(0);
  const [media, setMedia] = useState<PreparedMedia | null>(null);
  const [caption, setCaption] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Voz: grava com o mesmo gravador das mensagens de voz; publicar termina a gravação.
  const capture = useRef<VoiceCapture | null>(null);
  const [since, setSince] = useState<number | null>(null);
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (since == null) return;
    const h = window.setInterval(() => setNow(Date.now()), 200);
    return () => window.clearInterval(h);
  }, [since]);
  useEffect(
    () => () => {
      if (capture.current) {
        void capture.current.stop().catch(() => {});
        void commands.voiceCancel().catch(() => {});
        capture.current = null;
      }
    },
    [],
  );
  async function record() {
    setError(null);
    const c = new VoiceCapture();
    try {
      await c.start();
      capture.current = c;
      setSince(Date.now());
      setNow(Date.now());
    } catch (e) {
      await c.stop().catch(() => {});
      void commands.voiceCancel().catch(() => {});
      setError(String(e).includes("Permission") || String(e).includes("NotAllowed") ? t("Sem acesso ao microfone. Permita o uso do microfone para gravar.") : errorText(e));
    }
  }

  // Foto ou vídeo: abre o seletor do Windows logo de início.
  useEffect(() => {
    if (mode !== "media") return;
    let alive = true;
    void commands
      .pickFiles("media")
      .then(async (paths) => {
        const p = paths[0];
        if (!p) return alive && onCancel();
        const prepared = await commands.prepareMedia(p);
        if (prepared.kind !== "image" && prepared.kind !== "video") {
          void commands.discardPrepared(prepared.file).catch(() => {});
          throw new Error(t("status aceita só foto ou vídeo"));
        }
        if (alive) setMedia(prepared);
      })
      .catch((e: unknown) => alive && setError(errorText(e)));
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode]);

  function cancel() {
    if (media) void commands.discardPrepared(media.file).catch(() => {});
    if (capture.current) {
      void capture.current.stop().catch(() => {});
      void commands.voiceCancel().catch(() => {});
      capture.current = null;
    }
    onCancel();
  }

  async function publish() {
    setBusy(true);
    setError(null);
    try {
      if (mode === "text") {
        await commands.postTextStatus(text, STATUS_COLORS[color]!, font);
      } else if (mode === "voice") {
        const c = capture.current;
        capture.current = null;
        setSince(null);
        if (c) await c.stop();
        await commands.postVoiceStatus();
      } else if (media) {
        const meta = await readMeta(media);
        await commands.postMediaStatus(media, caption.trim() || null, meta.thumbnail);
      }
      onDone();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }

  const bg = argbToCss(STATUS_COLORS[color]);
  return (
    <div className="flex h-full flex-col" style={{ background: mode === "text" ? bg : "#101614" }}>
      <header className="flex items-center gap-2 px-4 py-3 text-white">
        <button type="button" aria-label={t("Cancelar")} title={t("Cancelar")} className="flex h-9 w-9 items-center justify-center rounded-full hover:bg-white/10" onClick={cancel}>
          <Icon name="close" size={20} />
        </button>
        <span className="flex-1 font-medium">{mode === "text" ? t("Status de texto") : mode === "voice" ? t("Status de voz") : t("Foto ou vídeo")}</span>
        {mode === "text" && (
          <>
            <button type="button" className="rounded-lg px-2.5 py-1 text-sm hover:bg-white/10" style={{ fontFamily: STATUS_FONTS[font]!.css }} title={t("Trocar a fonte")} onClick={() => setFont((f) => (f + 1) % STATUS_FONTS.length)}>
              {t("Aa ·")} {STATUS_FONTS[font]!.label}
            </button>
            <div className="flex gap-1" role="radiogroup" aria-label={t("Cor de fundo")}>
              {STATUS_COLORS.map((c, i) => (
                <button key={c} type="button" role="radio" aria-checked={i === color} aria-label={t("Cor {0}", { 0: i + 1 })} className={`h-6 w-6 rounded-full border-2 ${i === color ? "border-white" : "border-white/30"}`} style={{ background: argbToCss(c) }} onClick={() => setColor(i)} />
              ))}
            </div>
          </>
        )}
      </header>
      <div className="flex min-h-0 flex-1 items-center justify-center p-8">
        {mode === "text" ? (
          <textarea
            autoFocus
            maxLength={MAX}
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder={t("Digite um status")}
            aria-label={t("Texto do status")}
            className="h-full max-h-[60vh] w-full max-w-[560px] resize-none bg-transparent text-center text-3xl leading-snug text-white outline-none placeholder:text-white/60"
            style={{ fontFamily: STATUS_FONTS[font]!.css }}
          />
        ) : mode === "voice" ? (
          since == null ? (
            <button type="button" className="flex flex-col items-center gap-3 text-white" onClick={() => void record()}>
              <span className="flex h-24 w-24 items-center justify-center rounded-full bg-white/15 hover:bg-white/25">
                <Icon name="mic" size={40} />
              </span>
              <span className="text-sm text-white/80">{t("Toque para gravar")}</span>
            </button>
          ) : (
            <div className="flex flex-col items-center gap-3 text-white" role="status" aria-live="polite">
              <span className="flex h-24 w-24 animate-pulse items-center justify-center rounded-full bg-danger/80">
                <Icon name="mic" size={40} />
              </span>
              <span className="text-2xl tabular-nums">{formatClock((now - since) / 1000)}</span>
              <span className="text-sm text-white/70">{t("Gravando… publique quando terminar")}</span>
            </div>
          )
        ) : media ? (
          media.kind === "video" ? <video src={media.url} controls className="max-h-full max-w-full rounded-lg" /> : <img src={media.url} alt={t("Prévia")} className="max-h-full max-w-full rounded-lg object-contain" />
        ) : (
          !error && <span className="text-white/70">{t("Escolha uma foto ou um vídeo…")}</span>
        )}
      </div>
      <footer className="flex items-center gap-3 px-6 pb-5">
        {mode === "media" && media && (
          <input value={caption} onChange={(e) => setCaption(e.target.value)} placeholder={t("Adicione uma legenda…")} aria-label={t("Legenda")} maxLength={MAX} className="min-w-0 flex-1 rounded-full bg-white/10 px-4 py-2 text-sm text-white outline-none placeholder:text-white/60" />
        )}
        {mode === "text" && <span className="flex-1 text-xs text-white/70">{text.length}/{MAX}</span>}
        <button
          type="button"
          aria-label={t("Publicar status")}
          title={t("Publicar")}
          disabled={busy || (mode === "text" ? !text.trim() : mode === "voice" ? since == null : !media)}
          className="flex h-12 w-12 items-center justify-center rounded-full bg-white text-[#101614] disabled:opacity-40"
          onClick={() => void publish()}
        >
          {busy ? <span className="h-5 w-5 animate-spin rounded-full border-2 border-current border-t-transparent" /> : <Icon name="send" size={20} />}
        </button>
      </footer>
      {error && (
        <p className="m-0 bg-black/40 px-6 py-2 text-center text-sm text-white" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
