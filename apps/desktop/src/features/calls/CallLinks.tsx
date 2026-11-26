// Links de chamada (J07): criar um link (voz ou vídeo) para copiar e mandar, e entrar numa chamada por um link
// colado. Antes de entrar, a prévia mostra quem criou e se há sala de espera.
import { useState } from "react";
import { commands, type CallLinkPreview } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";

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
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mx-2 mb-2 flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
      <div className="flex items-center gap-2">
        <span className="flex-1 font-medium">Link de chamada</span>
        <button type="button" disabled={busy} className="flex items-center gap-1 rounded-lg px-2 py-1 text-xs hover:bg-surface disabled:opacity-50" onClick={() => void run(commands.createCallLink(false), (u) => (setMade(u), setCopied(false)))}>
          <Icon name="phone" size={14} /> Criar de voz
        </button>
        <button type="button" disabled={busy} className="flex items-center gap-1 rounded-lg px-2 py-1 text-xs hover:bg-surface disabled:opacity-50" onClick={() => void run(commands.createCallLink(true), (u) => (setMade(u), setCopied(false)))}>
          <Icon name="video" size={14} /> Criar de vídeo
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
                .catch((e: unknown) => setError(String(e)))
            }
          >
            <Icon name="copy" size={12} /> {copied ? "Copiado" : "Copiar"}
          </button>
          <button type="button" disabled={busy} className="shrink-0 rounded bg-accent px-2 py-0.5 font-medium text-on-accent disabled:opacity-50" onClick={() => void run(commands.joinCallLink(made), () => {})}>
            Entrar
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
          placeholder="Colar um link de chamada"
          aria-label="Link de chamada para entrar"
          className="min-w-0 flex-1 rounded-lg bg-surface px-2 py-1.5 text-sm outline-none ring-accent focus:ring-2"
        />
        <button type="submit" disabled={busy || !link.trim()} className="shrink-0 rounded-lg px-2 py-1.5 text-xs hover:bg-surface disabled:opacity-50">
          Ver
        </button>
      </form>
      {preview && (
        <div className="flex items-center gap-2 rounded-lg bg-surface px-2 py-1.5 text-xs">
          <span className="min-w-0 flex-1">
            Chamada de {preview.video ? "vídeo" : "voz"} de <strong>{preview.creator_name}</strong>
            {preview.waiting_room && !preview.is_admin ? " · com aprovação para entrar" : ""}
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
            Entrar
          </button>
        </div>
      )}
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}
