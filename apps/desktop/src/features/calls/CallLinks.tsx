// Links de chamada (J07): criar um link (voz ou vídeo) para copiar e mandar, e entrar numa chamada por um link
// colado. Antes de entrar, a prévia mostra quem criou e se há sala de espera.
import { useState } from "react";
import { commands, type CallLinkPreview } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { errorText, t } from "../../lib/i18n";

export function CallLinks() {
  const [made, setMade] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [link, setLink] = useState("");
  const [preview, setPreview] = useState<CallLinkPreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = async <T,>(p: Promise<T>, then: (v: T) => void) => {
    setBusy(true);
    setError(null);
    try {
      then(await p);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mx-2 mb-2 flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
      <div className="flex items-center gap-2">
        <span className="flex-1 font-medium">{t("Link de chamada")}</span>
        <button type="button" disabled={busy} className="flex items-center gap-1 rounded-lg px-2 py-1 text-xs hover:bg-surface disabled:opacity-50" onClick={() => void run(commands.createCallLink(false), (u) => (setMade(u), setCopied(false)))}>
          <Icon name="phone" size={14} /> {t("Criar de voz")}
        </button>
        <button type="button" disabled={busy} className="flex items-center gap-1 rounded-lg px-2 py-1 text-xs hover:bg-surface disabled:opacity-50" onClick={() => void run(commands.createCallLink(true), (u) => (setMade(u), setCopied(false)))}>
          <Icon name="video" size={14} /> {t("Criar de vídeo")}
        </button>
      </div>
      {made && (
        <div className="flex items-center gap-2 rounded-lg bg-surface px-2 py-1 text-xs">
          <span className="min-w-0 flex-1 truncate">{made}</span>
          <button
            type="button"
            className="flex shrink-0 items-center gap-1 rounded px-2 py-0.5 hover:bg-surface-2"
            onClick={() =>
              void navigator.clipboard
                .writeText(made)
                .then(() => setCopied(true))
                .catch((e: unknown) => setError(errorText(e)))
            }
          >
            <Icon name="copy" size={12} /> {copied ? t("Copiado") : t("Copiar")}
          </button>
          <button type="button" disabled={busy} className="shrink-0 rounded bg-accent px-2 py-0.5 font-medium text-on-accent disabled:opacity-50" onClick={() => void run(commands.joinCallLink(made), () => {})}>
            {t("Entrar")}
          </button>
        </div>
      )}
      <form
        className="flex items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (link.trim()) void run(commands.previewCallLink(link.trim()), setPreview);
        }}
      >
        <input
          value={link}
          onChange={(e) => {
            setLink(e.target.value);
            setPreview(null);
          }}
          placeholder={t("Colar um link de chamada")}
          aria-label={t("Link de chamada para entrar")}
          className="min-w-0 flex-1 rounded-lg bg-surface px-2 py-1.5 text-sm outline-none ring-accent focus:ring-2"
        />
        <button type="submit" disabled={busy || !link.trim()} className="shrink-0 rounded-lg px-2 py-1.5 text-xs hover:bg-surface disabled:opacity-50">
          {t("Ver")}
        </button>
      </form>
      {preview && (
        <div className="flex items-center gap-2 rounded-lg bg-surface px-2 py-1.5 text-xs">
          <span className="min-w-0 flex-1">
            {preview.video ? t("Chamada de vídeo de {0}", { 0: preview.creator_name }) : t("Chamada de voz de {0}", { 0: preview.creator_name })}
            {preview.waiting_room && !preview.is_admin ? t(" · com aprovação para entrar") : ""}
          </span>
          <button
            type="button"
            disabled={busy}
            className="shrink-0 rounded bg-accent px-2 py-0.5 font-medium text-on-accent disabled:opacity-50"
            onClick={() =>
              void run(commands.joinCallLink(preview.url), () => {
                setPreview(null);
                setLink("");
              })
            }
          >
            {t("Entrar")}
          </button>
        </div>
      )}
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}
