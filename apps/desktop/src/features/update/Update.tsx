// Atualização (Fase 14): o aviso de versão nova (aparece quando a procura automática acha uma) e o bloco do "Sobre"
// para procurar na hora. Instalar baixa, confere a assinatura e reinicia o app na versão nova.
import { useEffect, useState } from "react";
import { commands, events, type UpdateInfo } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { formatSize } from "../../lib/format";

function useInstall() {
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<{ downloaded: number; total: number | null } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const un = events.updateProgressEvent.listen((e) => setProgress({ downloaded: e.payload.downloaded ?? 0, total: e.payload.total ?? null }));
    return () => {
      void un.then((f) => f());
    };
  }, []);
  const install = () => {
    setBusy(true);
    setError(null);
    void commands
      .installUpdate()
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };
  const label = progress
    ? progress.total
      ? `${Math.round((100 * progress.downloaded) / progress.total)}%`
      : formatSize(progress.downloaded)
    : null;
  return { busy, label, error, install };
}

/** Faixa no topo quando há versão nova. */
export function UpdateBanner() {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  // "Depois" esconde a faixa daquela versão; uma versão mais nova volta a aparecer.
  const [hidden, setHidden] = useState<string | null>(null);
  const { busy, label, error, install } = useInstall();
  useEffect(() => {
    const un = events.updateAvailableEvent.listen((e) => setInfo(e.payload));
    return () => {
      void un.then((f) => f());
    };
  }, []);
  if (!info || hidden === info.version) return null;
  return (
    <div role="status" className="flex items-center gap-3 bg-accent-soft px-4 py-1.5 text-sm">
      <span className="min-w-0 flex-1 truncate">{t("Versão {0} disponível.", { 0: info.version })}</span>
      {error && <span className="text-xs text-danger">{error}</span>}
      <button type="button" disabled={busy} className="rounded-lg bg-accent px-3 py-1 text-xs font-medium text-on-accent disabled:opacity-60" onClick={install}>
        {busy ? (label ?? t("Baixando…")) : t("Atualizar e reiniciar")}
      </button>
      <button type="button" className="rounded px-2 py-1 text-xs text-muted hover:text-text" onClick={() => setHidden(info.version)}>
        {t("Depois")}
      </button>
    </div>
  );
}

/** Bloco do "Sobre": procurar agora e instalar. */
export function UpdateCheck({ version }: { version: string }) {
  const [state, setState] = useState<"idle" | "checking" | "none" | "found">("idle");
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [checkError, setCheckError] = useState<string | null>(null);
  const { busy, label, error, install } = useInstall();
  const check = () => {
    setState("checking");
    setCheckError(null);
    void commands
      .checkUpdate()
      .then((u) => {
        setInfo(u);
        setState(u ? "found" : "none");
      })
      .catch((e: unknown) => {
        setCheckError(errorText(e));
        setState("idle");
      });
  };
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center gap-2">
        <button type="button" disabled={state === "checking" || busy} className="rounded-lg px-2 py-1 text-xs hover:bg-surface disabled:opacity-50" onClick={check}>
          {state === "checking" ? t("Procurando…") : t("Procurar atualizações")}
        </button>
        {state === "none" && <span className="text-xs text-muted">{t("Você está na versão mais recente ({0}).", { 0: version })}</span>}
      </div>
      {state === "found" && info && (
        <div className="flex flex-col gap-1 rounded-lg bg-surface p-2 text-xs">
          <span>{t("Versão {0} disponível.", { 0: info.version })}</span>
          {info.notes && <span className="whitespace-pre-line text-muted">{info.notes}</span>}
          <button type="button" disabled={busy} className="self-start rounded bg-accent px-2 py-1 font-medium text-on-accent disabled:opacity-60" onClick={install}>
            {busy ? (label ?? t("Baixando…")) : t("Atualizar e reiniciar")}
          </button>
        </div>
      )}
      {(checkError ?? error) && <span className="text-xs text-danger">{checkError ?? error}</span>}
    </div>
  );
}
