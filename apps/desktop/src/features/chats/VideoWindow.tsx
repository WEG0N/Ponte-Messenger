// Vídeo em janela flutuante (0.1.14, popout.rs): a janela pequena e sempre por cima mostra só o vídeo, continuando de
// onde a pessoa parou na conversa. Fechar a janela para o vídeo.
import { useEffect, useRef, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";

export type VideoTarget = { chat: string; id: string; at: number };

/** Lê "#video=<conversa>|<id>|<segundos>" (só valores no formato esperado). */
export function popoutVideo(hash: string = location.hash): VideoTarget | null {
  if (!hash.startsWith("#video=")) return null;
  const [chat, id, at] = decodeURIComponent(hash.slice("#video=".length)).split("|");
  if (!chat || !id || !/^[\w.:-]+@[\w.-]+$/.test(chat) || !/^[\w-]+$/.test(id)) return null;
  const secs = Number(at);
  return { chat, id, at: Number.isFinite(secs) && secs > 0 ? secs : 0 };
}

export function VideoWindow({ chat, id, at }: VideoTarget) {
  const [url, setUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const video = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    void commands
      .mediaUrl(chat, id)
      .then(setUrl)
      .catch((e: unknown) => setError(errorText(e)));
  }, [chat, id]);
  return (
    <div className="flex h-screen w-screen items-center justify-center bg-black">
      {error ? (
        <p className="m-0 p-4 text-center text-sm text-white/80">{error}</p>
      ) : url ? (
        <video
          ref={video}
          src={url}
          controls
          autoPlay
          aria-label={t("Vídeo")}
          className="h-full w-full object-contain"
          onLoadedMetadata={(e) => {
            if (at > 0 && at < e.currentTarget.duration) e.currentTarget.currentTime = at;
          }}
        />
      ) : (
        <span className="h-8 w-8 animate-spin rounded-full border-2 border-white border-t-transparent" />
      )}
    </div>
  );
}
