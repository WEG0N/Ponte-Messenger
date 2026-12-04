// Armazenamento (L05): quanto a mídia baixada ocupa neste computador, por tipo e por conversa, e liberar espaço. O
// que sai pode ser baixado de novo ao abrir; mídia ainda não enviada não sai.
import { useEffect, useState } from "react";
import { commands, type StorageView } from "../../lib/ipc/bindings";
import { formatSize } from "../../lib/format";
import { KIND_LABEL } from "../../lib/storage";
import { MediaLibrary } from "./MediaLibrary";
import { errorText, plural, t } from "../../lib/i18n";

export function StorageSettings() {
  const [v, setV] = useState<StorageView | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<{ chat: string | null; kind: string | null; label: string } | null>(null);
  const [library, setLibrary] = useState(false);

  const load = () => void commands.storageUsage().then(setV).catch((e: unknown) => setError(errorText(e)));
  useEffect(load, []);

  const clear = (chat: string | null, kind: string | null) => {
    setBusy(true);
    setError(null);
    void commands
      .clearStorage(chat, kind)
      .then((n) => setNote(n === 0 ? t("Nada para liberar.") : plural(n, "{n} arquivo liberado.", "{n} arquivos liberados.")))
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => {
        setBusy(false);
        setConfirm(null);
        load();
      });
  };

  if (!v) return <div className="rounded-xl bg-surface-2 p-3 text-sm text-muted">{error ?? t("Medindo…")}</div>;
  const row = "flex items-center justify-between gap-2 py-1";
  return (
    <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
      <div className="flex items-center justify-between">
        <span>
          {t("Mídia neste computador:")} <strong>{formatSize(v.total_bytes)}</strong>
        </span>
        <span className="flex gap-1">
          <button type="button" disabled={v.total_bytes === 0} className="rounded-lg px-2 py-1 text-xs text-accent hover:bg-surface disabled:opacity-40" onClick={() => setLibrary(true)}>
            {t("Ver arquivos")}
          </button>
          <button type="button" disabled={busy || v.total_bytes === 0} className="rounded-lg px-2 py-1 text-xs text-danger hover:bg-surface disabled:opacity-40" onClick={() => setConfirm({ chat: null, kind: null, label: t("toda a mídia baixada") })}>
            {t("Liberar tudo")}
          </button>
        </span>
      </div>
      {library && <MediaLibrary onClose={() => setLibrary(false)} onChanged={load} />}
      {v.by_kind.length > 0 && (
        <div className="flex flex-col divide-y divide-border">
          {v.by_kind.map((k) => (
            <div key={k.key} className={row}>
              <span className="min-w-0 flex-1">{KIND_LABEL[k.key] ?? k.key}</span>
              <span className="text-xs text-muted">
                {k.files} · {formatSize(k.bytes)}
              </span>
              <button type="button" disabled={busy} className="rounded px-2 py-0.5 text-xs hover:bg-surface disabled:opacity-40" onClick={() => setConfirm({ chat: null, kind: k.key, label: (KIND_LABEL[k.key] ?? k.key).toLowerCase() })}>
                {t("Liberar")}
              </button>
            </div>
          ))}
        </div>
      )}
      {v.by_chat.length > 0 && (
        <>
          <div className="mt-1 text-xs font-medium text-muted">{t("Conversas que mais ocupam")}</div>
          <div className="flex max-h-56 flex-col divide-y divide-border overflow-y-auto">
            {v.by_chat.map((c) => (
              <div key={c.key} className={row}>
                <span className="min-w-0 flex-1 truncate">{c.name}</span>
                <span className="text-xs text-muted">
                  {c.files} · {formatSize(c.bytes)}
                </span>
                <button type="button" disabled={busy} className="rounded px-2 py-0.5 text-xs hover:bg-surface disabled:opacity-40" onClick={() => setConfirm({ chat: c.key, kind: null, label: t("a mídia de {0}", { 0: c.name }) })}>
                  {t("Liberar")}
                </button>
              </div>
            ))}
          </div>
        </>
      )}
      {(v.pending_bytes ?? 0) > 0 && <p className="m-0 text-xs text-muted">{formatSize(v.pending_bytes ?? 0)} {t("de mídia ainda não enviada ficam até o envio terminar.")}</p>}
      {confirm && (
        <div className="flex flex-col gap-2 rounded-lg bg-surface p-2 text-xs">
          <span>
            {t("Liberar")} {confirm.label}{t("? Os arquivos saem deste computador; as mensagens ficam, e a mídia pode ser baixada de novo ao abrir.")}
          </span>
          <div className="flex gap-2">
            <button type="button" disabled={busy} className="rounded bg-danger px-2 py-1 font-medium text-white disabled:opacity-50" onClick={() => clear(confirm.chat, confirm.kind)}>
              {t("Liberar")}
            </button>
            <button type="button" className="rounded px-2 py-1 hover:bg-surface-2" onClick={() => setConfirm(null)}>
              {t("Cancelar")}
            </button>
          </div>
        </div>
      )}
      {note && <p className="m-0 text-xs text-ok">{note}</p>}
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}
