// Mídia no balão (Fase 6): miniatura borrada até carregar; imagens e figurinhas visíveis baixam sozinhas (até 8 MB),
// o resto quando o usuário pede. O arquivo vem cifrado do disco pelo protocolo media:// do núcleo.
import { useCallback, useEffect, useRef, useState } from "react";
import { useDragOut } from "../../lib/dragOut";
import { commands, type MessageView } from "../../lib/ipc/bindings";
import { formatClock, formatSize } from "../../lib/format";
import { Icon } from "../../ui/Icon";
import { currentLang, errorText, t } from "../../lib/i18n";
import { saving, usePreferences } from "../../lib/prefs";
import { nextSpeed, trackKey, usePlayer, voicePlayer } from "../../lib/voicePlayer";

const AUTO_MAX = 8 * 1024 * 1024;
/** Vídeos baixam sozinhos até este tamanho (D16), se a configuração deixar. */
const AUTO_VIDEO_MAX = 16 * 1024 * 1024;

function Viewer({ url, onClose, onSave }: { url: string; onClose: () => void; onSave: () => void }) {
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [onClose]);
  return (
    <div role="dialog" aria-label={t("Imagem")} className="fixed inset-0 z-50 flex flex-col bg-black/90" onClick={onClose}>
      <div className="flex justify-end gap-2 p-3" onClick={(e) => e.stopPropagation()}>
        <button type="button" className="flex items-center gap-2 rounded-lg px-3 py-1.5 text-sm text-white hover:bg-white/10" onClick={onSave}>
          <Icon name="archive" size={17} />
          {t("Salvar")}
        </button>
        <button type="button" aria-label={t("Fechar")} className="flex h-9 w-9 items-center justify-center rounded-lg text-white hover:bg-white/10" onClick={onClose}>
          <Icon name="close" size={20} />
        </button>
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center p-6">
        <img src={url} alt="" className="max-h-full max-w-full object-contain" onClick={(e) => e.stopPropagation()} />
      </div>
    </div>
  );
}

/** Forma de onda; com `progress` (0–1), a parte ainda não ouvida fica apagada, e com `onSeek` um clique pula para lá. */
function Waveform({ samples, onOut, progress = 0, onSeek }: { samples: number[] | null; onOut: boolean; progress?: number; onSeek?: (fraction: number) => void }) {
  const bars = samples && samples.length > 0 ? samples : Array.from({ length: 40 }, () => 20);
  const step = Math.max(1, Math.floor(bars.length / 40));
  const picked = bars.filter((_, i) => i % step === 0).slice(0, 40);
  return (
    <span
      className={`flex h-7 flex-1 items-center gap-[2px] ${onOut ? "text-bubble-out-meta" : "text-muted"} ${onSeek ? "cursor-pointer" : ""}`}
      aria-hidden
      onClick={
        onSeek
          ? (e) => {
              const r = e.currentTarget.getBoundingClientRect();
              if (r.width > 0) onSeek((e.clientX - r.left) / r.width);
            }
          : undefined
      }
    >
      {picked.map((v, i) => (
        <span
          key={i}
          className="w-[3px] rounded-full bg-current"
          style={{ height: `${Math.max(12, Math.min(100, v))}%`, opacity: progress > 0 && (i + 0.5) / picked.length > progress ? 0.4 : 1 }}
        />
      ))}
    </span>
  );
}

/** Álbum (D02): até 4 itens numa grade 2×2; o quarto mostra quantos faltam. */
export function AlbumGrid({ chat, items, onError }: { chat: string; items: MessageView[]; onError: (e: string) => void }) {
  const [all, setAll] = useState(false);
  const shown = all ? items : items.slice(0, 4);
  const rest = items.length - 4;
  return (
    <div className="mb-1 grid w-[300px] grid-cols-2 gap-1" role="group" aria-label={t("Álbum com {0} itens", { 0: items.length })}>
      {shown.map((x, i) => (
        <div key={x.id} className="relative aspect-square overflow-hidden rounded-lg">
          <MediaBlock chat={chat} m={x} onError={onError} tile />
          {!all && i === 3 && rest > 0 && (
            <button type="button" className="absolute inset-0 flex items-center justify-center bg-black/55 text-2xl font-semibold text-white" onClick={() => setAll(true)}>
              +{rest}
            </button>
          )}
        </div>
      ))}
    </div>
  );
}

export function MediaBlock({ chat, m, onError, tile = false }: { chat: string; m: MessageView; onError: (e: string) => void; tile?: boolean }) {
  const media = m.media!;
  const [url, setUrl] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [viewer, setViewer] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  const [transcribing, setTranscribing] = useState(false);
  const player = usePlayer();
  const ref = useRef<HTMLDivElement>(null);
  const videoEl = useRef<HTMLVideoElement>(null);
  const visual = media.kind === "image" || media.kind === "sticker";
  const [prefs] = usePreferences();
  // Baixado sozinho em segundo plano (D16): o clique toca na hora.
  const [prefetched, setPrefetched] = useState(false);
  // GIF (D04): baixa sozinho como as imagens e toca em loop, sem som.
  const gif = m.gif && media.kind === "video";
  const size = media.size ?? 0;
  // Arrastar para o Explorador (M05): só a mídia já baixada.
  const drag = useDragOut(media.downloaded || !!url || prefetched, () => {
    void commands.dragMediaOut(chat, m.id).catch((e: unknown) => onError(errorText(e)));
  });

  const load = useCallback(async () => {
    setBusy(true);
    try {
      setUrl(await commands.mediaUrl(chat, m.id));
    } catch (e) {
      onError(errorText(e));
    } finally {
      setBusy(false);
    }
  }, [chat, m.id, onError]);

  const save = async () => {
    try {
      setSaved(await commands.saveMedia(chat, m.id));
    } catch (e) {
      onError(errorText(e));
    }
  };

  // Imagens e figurinhas: baixa quando aparecem na tela (D01: nada fora da tela).
  useEffect(() => {
    if (url || !((visual && (media.kind === "sticker" || prefs.auto_photos)) || gif) || (!media.downloaded && size > AUTO_MAX) || !ref.current) return;
    const io = new IntersectionObserver(
      ([e]) => {
        if (e?.isIntersecting) {
          io.disconnect();
          void load();
        }
      },
      { rootMargin: "300px" },
    );
    io.observe(ref.current);
    return () => io.disconnect();
  }, [url, visual, gif, media.downloaded, size, load, prefs.auto_photos]);

  // Áudio, vídeo e documento (D16): baixa em segundo plano quando aparece, se a configuração deixar.
  const wantsPrefetch =
    !visual &&
    !gif &&
    !media.downloaded &&
    !prefetched &&
    ((media.kind === "video" && prefs.auto_video && size <= AUTO_VIDEO_MAX && !saving(prefs)) ||
      ((media.kind === "audio" || media.kind === "voice_note") && prefs.auto_audio && size <= AUTO_MAX) ||
      (media.kind === "document" && prefs.auto_documents && size <= AUTO_MAX && !saving(prefs)));
  useEffect(() => {
    if (!wantsPrefetch || !ref.current) return;
    const io = new IntersectionObserver(
      ([e]) => {
        if (e?.isIntersecting) {
          io.disconnect();
          void commands
            .mediaUrl(chat, m.id)
            .then(() => setPrefetched(true))
            .catch(() => {});
        }
      },
      { rootMargin: "300px" },
    );
    io.observe(ref.current);
    return () => io.disconnect();
  }, [wantsPrefetch, chat, m.id]);

  const ratio = media.width && media.height ? media.width / media.height : 4 / 3;

  // Figurinha com som (0.1.14): o áudio é a mídia `{id}#audio` e toca pelo player único.
  const soundId = `${m.id}#audio`;
  const soundOn = player.playing && player.track != null && trackKey(player.track.chat, player.track.id) === trackKey(chat, soundId);
  const playSound = async () => {
    try {
      const u = await commands.mediaUrl(chat, soundId);
      voicePlayer.play({ chat, id: soundId, url: u, title: m.from_me ? t("Você") : (m.sender_name ?? ""), fromMe: m.from_me, sender: m.sender ?? null, voice: false });
    } catch (e) {
      onError(errorText(e));
    }
  };

  if (visual) {
    const sticker = media.kind === "sticker";
    const withSound = sticker && m.sticker_audio;
    const w = sticker ? 160 : Math.min(320, Math.round(260 * Math.min(Math.max(ratio, 0.6), 1.6)));
    return (
      <div ref={ref} {...drag} className={tile ? "relative h-full w-full bg-black/10" : `relative mb-1 overflow-hidden ${sticker ? "" : "rounded-xl bg-black/10"}`} style={tile ? undefined : { width: w, aspectRatio: sticker ? "1" : String(ratio) }}>
        {media.thumbnail && !url && <img src={media.thumbnail} alt="" className="absolute inset-0 h-full w-full scale-110 object-cover blur-md" />}
        {url && (
          <button
            type="button"
            className="absolute inset-0"
            aria-label={withSound ? t("Tocar o som da figurinha") : t("Abrir imagem")}
            onClick={() => (withSound ? void playSound() : !sticker && setViewer(true))}
          >
            <img src={url} alt={withSound ? t("Figurinha com som") : sticker ? t("Figurinha") : t("Foto")} className={`h-full w-full ${sticker ? "object-contain" : "object-cover"}`} />
          </button>
        )}
        {withSound && (
          <span className={`pointer-events-none absolute bottom-1 left-1 flex h-7 w-7 items-center justify-center rounded-full text-white shadow ${soundOn ? "bg-accent" : "bg-black/55"}`} aria-hidden>
            <Icon name="volume" size={16} />
          </span>
        )}
        {!url && (busy || size <= AUTO_MAX || media.downloaded) && (
          <span className="absolute inset-0 flex items-center justify-center">
            <span className="h-8 w-8 animate-spin rounded-full border-2 border-white/80 border-t-transparent" aria-label={t("Carregando")} />
          </span>
        )}
        {!url && !busy && size > AUTO_MAX && !media.downloaded && (
          <button type="button" className="absolute inset-0 flex items-center justify-center" onClick={() => void load()}>
            <span className="rounded-full bg-black/60 px-3 py-1.5 text-sm text-white">{t("Baixar")} {formatSize(media.size)}</span>
          </button>
        )}
        {viewer && url && <Viewer url={url} onClose={() => setViewer(false)} onSave={() => void save()} />}
      </div>
    );
  }

  if (gif) {
    return (
      <div ref={ref} {...drag} className="relative mb-1 overflow-hidden rounded-xl bg-black/10" style={{ width: 260, aspectRatio: String(Math.min(Math.max(ratio, 0.6), 1.8)) }}>
        {url ? (
          <video src={url} autoPlay loop muted playsInline aria-label={t("GIF")} className="h-full w-full object-cover" />
        ) : (
          <button type="button" className="absolute inset-0 flex items-center justify-center" onClick={() => void load()} aria-label={t("Reproduzir GIF")}>
            {media.thumbnail && <img src={media.thumbnail} alt="" className="absolute inset-0 h-full w-full object-cover" />}
            <span className="relative rounded-full bg-black/60 px-3 py-1.5 text-sm font-semibold text-white">
              {busy ? <span className="inline-block h-4 w-4 animate-spin rounded-full border-2 border-white border-t-transparent" /> : t("GIF")}
            </span>
          </button>
        )}
        {url && <span className="pointer-events-none absolute bottom-2 left-2 rounded bg-black/60 px-1.5 text-[11px] font-semibold text-white">{t("GIF")}</span>}
      </div>
    );
  }

  // Vídeo-mensagem circular (D09): um clique baixa e toca com som; outro pausa.
  if (media.kind === "video" && m.round && !tile) {
    return (
      <div ref={ref} {...drag} className="relative mb-1 h-[220px] w-[220px] overflow-hidden rounded-full bg-black">
        {url ? (
          <video
            src={url}
            autoPlay
            playsInline
            aria-label={t("Vídeo-mensagem")}
            className="h-full w-full cursor-pointer object-cover"
            onClick={(e) => {
              const v = e.currentTarget;
              if (v.paused) void v.play();
              else v.pause();
            }}
          />
        ) : (
          <button type="button" className="absolute inset-0 flex items-center justify-center" onClick={() => void load()} aria-label={t("Reproduzir vídeo-mensagem")}>
            {media.thumbnail && <img src={media.thumbnail} alt="" className="absolute inset-0 h-full w-full object-cover" />}
            <span className="relative flex h-14 w-14 items-center justify-center rounded-full bg-black/60 text-white">
              {busy ? <span className="h-7 w-7 animate-spin rounded-full border-2 border-white border-t-transparent" /> : "▶"}
            </span>
            {media.duration_secs ? (
              <span className="absolute bottom-5 left-1/2 -translate-x-1/2 rounded bg-black/60 px-1.5 text-xs text-white">{formatClock(media.duration_secs)}</span>
            ) : null}
          </button>
        )}
      </div>
    );
  }

  if (media.kind === "video") {
    return (
      <div ref={ref} {...drag} className={tile ? "relative h-full w-full bg-black" : "relative mb-1 overflow-hidden rounded-xl bg-black"} style={tile ? undefined : { width: 300, aspectRatio: String(Math.min(Math.max(ratio, 0.6), 1.8)) }}>
        {url ? (
          <>
            <video ref={videoEl} src={url} controls autoPlay className="h-full w-full" />
            {!tile && (
              <button
                type="button"
                aria-label={t("Abrir em janela flutuante")}
                title={t("Abrir em janela flutuante (fica por cima das outras janelas)")}
                className="absolute right-2 top-2 flex h-8 w-8 items-center justify-center rounded-full bg-black/55 text-white hover:bg-black/75"
                onClick={() => {
                  const v = videoEl.current;
                  const at = v?.currentTime ?? 0;
                  v?.pause();
                  void commands.openVideoWindow(chat, m.id, at).catch(() => {});
                }}
              >
                <Icon name="pip" size={16} />
              </button>
            )}
          </>
        ) : (
          <button type="button" className="absolute inset-0 flex items-center justify-center" onClick={() => void load()} aria-label={t("Reproduzir vídeo")}>
            {media.thumbnail && <img src={media.thumbnail} alt="" className="absolute inset-0 h-full w-full object-cover" />}
            <span className="relative flex h-14 w-14 items-center justify-center rounded-full bg-black/60 text-white">
              {busy ? <span className="h-7 w-7 animate-spin rounded-full border-2 border-white border-t-transparent" /> : "▶"}
            </span>
            <span className="absolute bottom-2 left-2 rounded bg-black/60 px-1.5 text-xs text-white">
              {media.duration_secs ? formatClock(media.duration_secs) : formatSize(media.size)}
            </span>
          </button>
        )}
      </div>
    );
  }

  if (media.kind === "voice_note" || media.kind === "audio") {
    // Toca no player único do app (lib/voicePlayer): continua ao trocar de conversa.
    const mine = player.track != null && trackKey(player.track.chat, player.track.id) === trackKey(chat, m.id);
    const progress = mine && player.duration > 0 ? player.time / player.duration : 0;
    const play = async () => {
      if (mine) {
        voicePlayer.toggle();
        return;
      }
      setBusy(true);
      try {
        const u = url ?? (await commands.mediaUrl(chat, m.id));
        setUrl(u);
        voicePlayer.play({
          chat,
          id: m.id,
          url: u,
          title: m.from_me ? t("Você") : (m.sender_name ?? ""),
          fromMe: m.from_me,
          sender: m.sender ?? null,
          voice: media.kind === "voice_note",
        });
      } catch (e) {
        onError(errorText(e));
      } finally {
        setBusy(false);
      }
    };
    return (
      <div ref={ref} {...drag} className="mb-1 flex w-[260px] flex-col gap-1">
      <div className="flex items-center gap-2">
        <button
          type="button"
          aria-label={mine && player.playing ? t("Pausar") : t("Ouvir")}
          className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-full ${m.from_me ? "bg-white/20" : "bg-accent text-on-accent"}`}
          onClick={() => void play()}
        >
          {busy ? <span className="h-5 w-5 animate-spin rounded-full border-2 border-current border-t-transparent" /> : mine && player.playing ? "❚❚" : "▶"}
        </button>
        <Waveform samples={media.waveform ?? null} onOut={m.from_me} progress={progress} onSeek={mine ? (f) => voicePlayer.seek(f) : undefined} />
        <span className="shrink-0 text-xs tabular-nums opacity-80">
          {mine && player.time > 0 ? formatClock(player.time) : media.duration_secs ? formatClock(media.duration_secs) : ""}
        </span>
        {mine && (
          <button
            type="button"
            title={t("Velocidade")}
            aria-label={t("Velocidade {0}×", { 0: player.speed })}
            className="shrink-0 rounded-full bg-black/10 px-2 py-1 text-xs font-semibold"
            onClick={() => voicePlayer.setSpeed(nextSpeed(player.speed))}
          >
            {player.speed.toLocaleString(currentLang())}
            {t("×")}
          </button>
        )}
      </div>
      {/* Transcrição local (D08) */}
      {m.transcript ? (
        <p className="m-0 border-l-2 border-current/30 pl-2 text-[13px] italic opacity-90">{m.transcript}</p>
      ) : (
        <button
          type="button"
          disabled={transcribing}
          className="self-start rounded-full px-2 py-0.5 text-xs opacity-75 hover:bg-black/10 hover:opacity-100 disabled:opacity-50"
          title={t("Transcrever neste computador (o áudio não sai daqui)")}
          onClick={() => {
            setTranscribing(true);
            void commands
              .transcribeMessage(chat, m.id)
              .catch((e: unknown) => onError(errorText(e)))
              .finally(() => setTranscribing(false));
          }}
        >
          {transcribing ? t("Transcrevendo…") : t("Transcrever")}
        </button>
      )}
      </div>
    );
  }

  // Documento
  const ext = (media.file_name?.split(".").pop() ?? media.mimetype?.split("/").pop() ?? "").slice(0, 5).toUpperCase();
  return (
    <div ref={ref} {...drag} className={`mb-1 flex w-[280px] items-center gap-3 rounded-xl p-2.5 ${m.from_me ? "bg-black/10" : "bg-surface-2"}`}>
      <span className="flex h-11 w-9 shrink-0 items-center justify-center rounded-md bg-accent text-[10px] font-bold text-on-accent">{ext || "ARQ"}</span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm font-medium">{media.file_name ?? t("Documento")}</span>
        <span className="block text-xs opacity-75">{saved ? t("Salvo em Downloads") : formatSize(media.size)}</span>
      </span>
      <button
        type="button"
        title={t("Salvar em Downloads")}
        aria-label={t("Salvar em Downloads")}
        className="flex h-8 w-8 items-center justify-center rounded-full hover:bg-black/10"
        onClick={() => void save()}
      >
        <Icon name="archive" size={17} />
      </button>
    </div>
  );
}
