// Atualização (Fase 14): o aviso de versão nova (aparece quando a procura automática acha uma) e o bloco do "Sobre"
// para procurar na hora. Instalar baixa, confere a assinatura e reinicia o app na versão nova.
import { useEffect, useState } from "react";
import { commands, events, type UpdateInfo } from "../../lib/ipc/bindings";
import { currentLang, errorText, t } from "../../lib/i18n";
import { formatSize } from "../../lib/format";
import { Icon } from "../../ui/Icon";
import { Notes } from "./WhatsNew";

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
  const percent = progress?.total ? Math.round((100 * progress.downloaded) / progress.total) : null;
  const label = progress ? (percent != null ? `${percent}%` : formatSize(progress.downloaded)) : null;
  return { busy, label, percent, error, install };
}

/** As notas no idioma da interface: o CHANGELOG traz o português e, depois de `<!-- en -->`, o inglês. */
export function notesFor(notes: string | null | undefined, lang: string): string {
  if (!notes) return "";
  const [pt, en] = notes.split("<!-- en -->");
  return (lang === "en" && en?.trim() ? en : pt ?? "").trim();
}

/** Primeira frase das notas (o resumo da versão), sem os itens. */
export function summaryOf(notes: string): string {
  const first = notes.split("\n").find((l) => l.trim() && !l.trim().startsWith("- "));
  return first?.trim() ?? "";
}

/** Faixa no topo quando há versão nova: cor cheia do tema, resumo da versão e as novidades a um clique. */
export function UpdateBanner() {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  // "Depois" esconde a faixa daquela versão; uma versão mais nova volta a aparecer.
  const [hidden, setHidden] = useState<string | null>(null);
  const [open, setOpen] = useState(false);
  const { busy, label, percent, error, install } = useInstall();
  useEffect(() => {
    const un = events.updateAvailableEvent.listen((e) => setInfo(e.payload));
    // O aviso pode ter chegado antes da faixa existir (app travado na abertura): pergunta ao núcleo.
    void commands
      .pendingUpdate()
      .then((u) => u && setInfo((cur) => cur ?? u))
      .catch(() => {});
    return () => {
      void un.then((f) => f());
    };
  }, []);
  if (!info || hidden === info.version) return null;
  const notes = notesFor(info.notes, currentLang());
  const summary = summaryOf(notes);
  return (
    <div role="status" aria-live="polite" className="update-banner relative bg-accent text-on-accent shadow-md">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-2.5">
        <span aria-hidden className="update-banner-icon flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-on-accent/20">
          <Icon name="refresh" size={18} />
        </span>
        <div className="flex min-w-0 flex-1 flex-col">
          <span className="text-sm font-semibold">{t("Nova versão do Ponte: {0}", { 0: info.version })}</span>
          {summary && <span className="truncate text-xs opacity-90">{summary}</span>}
          {error && <span className="text-xs font-medium">{error}</span>}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {notes && (
            <button
              type="button"
              aria-expanded={open}
              className="rounded-lg border border-on-accent/50 px-3 py-1.5 text-xs font-medium hover:bg-on-accent/15"
              onClick={() => setOpen((o) => !o)}
            >
              {open ? t("Fechar novidades") : t("O que mudou")}
            </button>
          )}
          <button
            type="button"
            disabled={busy}
            className="rounded-lg bg-on-accent px-4 py-1.5 text-xs font-semibold text-accent shadow-sm hover:opacity-90 disabled:opacity-80"
            onClick={install}
          >
            {busy ? (label ?? t("Baixando…")) : t("Atualizar e reiniciar")}
          </button>
          {!busy && (
            <button type="button" className="rounded-lg px-2 py-1.5 text-xs opacity-80 hover:opacity-100" onClick={() => setHidden(info.version)}>
              {t("Depois")}
            </button>
          )}
        </div>
      </div>
      {busy && (
        <div className="h-1 w-full bg-on-accent/20" aria-hidden>
          <div className="h-1 bg-on-accent transition-[width]" style={{ width: `${percent ?? 8}%` }} />
        </div>
      )}
      {open && notes && (
        <div className="max-h-64 overflow-y-auto border-t border-on-accent/20 bg-surface px-5 py-3 text-text">
          <Notes notes={notes} />
        </div>
      )}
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
