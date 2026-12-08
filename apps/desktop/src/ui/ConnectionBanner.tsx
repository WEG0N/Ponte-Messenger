// Faixa "sem conexão" (rodada 0.1.12): há quanto tempo, o motivo provável e "Tentar agora".
import { useEffect, useRef, useState } from "react";
import { commands, type ConnectionState } from "../lib/ipc/bindings";
import { errorText, t } from "../lib/i18n";
import { formatDuration } from "../lib/status";

/** O motivo provável, para quem lê a faixa. */
export function offlineReason(kind: ConnectionState["kind"], online: boolean): string {
  if (!online) return t("Este computador está sem internet.");
  if (kind === "connecting") return t("Conectando ao WhatsApp…");
  return t("O WhatsApp não respondeu. O Ponte tenta de novo sozinho.");
}

/**
 * O título da faixa. Conectando (inclusive logo depois de vincular, enquanto o WhatsApp manda as conversas) não é
 * "sem conexão": só diz há quanto tempo depois de 20 s.
 */
export function bannerTitle(kind: ConnectionState["kind"], online: boolean, secs: number): string {
  if (online && kind === "connecting") return secs >= 20 ? t("Conectando há {0}", { 0: formatDuration(secs) }) : t("Conectando");
  return secs >= 10 ? t("Sem conexão há {0}", { 0: formatDuration(secs) }) : t("Sem conexão");
}

export function ConnectionBanner({ state, dot }: { state: ConnectionState; dot: string }) {
  const since = useRef<number>(Date.now());
  const [now, setNow] = useState(Date.now());
  const [online, setOnline] = useState(navigator.onLine);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const tick = window.setInterval(() => setNow(Date.now()), 5000);
    const on = () => setOnline(true);
    const off = () => setOnline(false);
    window.addEventListener("online", on);
    window.addEventListener("offline", off);
    return () => {
      window.clearInterval(tick);
      window.removeEventListener("online", on);
      window.removeEventListener("offline", off);
    };
  }, []);
  const secs = Math.floor((now - since.current) / 1000);
  const retry = () => {
    setBusy(true);
    setError(null);
    commands
      .restartEngine()
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="flex flex-col gap-1 bg-surface-2 px-4 py-2 text-xs text-muted" role="status">
      <p className="m-0 flex items-center gap-2">
        <span className={`h-2 w-2 shrink-0 rounded-full ${dot}`} aria-hidden />
        <span className="min-w-0 flex-1">
          <span className="font-medium text-text">{bannerTitle(state.kind, online, secs)}</span>
          {" · "}
          {offlineReason(state.kind, online)}
        </span>
        {state.kind !== "connecting" && (
          <button type="button" disabled={busy} className="shrink-0 rounded-lg px-2 py-0.5 font-medium text-accent hover:bg-surface disabled:opacity-60" onClick={retry}>
            {busy ? t("Tentando…") : t("Tentar agora")}
          </button>
        )}
      </p>
      {error && <p className="m-0 text-danger">{error}</p>}
    </div>
  );
}
