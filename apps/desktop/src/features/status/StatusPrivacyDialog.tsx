// Privacidade do status (I06): meus contatos, meus contatos exceto alguns, ou só alguns. Sincroniza com o celular.
import { useEffect, useState } from "react";
import { commands, type StatusPrivacyView } from "../../lib/ipc/bindings";
import { errorText, plural, t } from "../../lib/i18n";
import { ContactPickerDialog } from "../chats/ContactPickerDialog";

type Mode = "contacts" | "except" | "only";

export function StatusPrivacyDialog({
  current,
  onClose,
  onSaved,
}: {
  current: StatusPrivacyView | null;
  onClose: () => void;
  onSaved: (p: StatusPrivacyView) => void;
}) {
  const start: Mode = current?.mode === "except" || current?.mode === "only" ? current.mode : "contacts";
  const [mode, setMode] = useState<Mode>(start);
  const [lists, setLists] = useState<Record<"except" | "only", string[]>>({
    except: current?.mode === "except" ? current.jids : [],
    only: current?.mode === "only" ? current.jids : [],
  });
  const [picking, setPicking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && !picking && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, picking, onClose]);

  const jids = mode === "contacts" ? [] : lists[mode];
  function save() {
    setBusy(true);
    setError(null);
    void commands
      .setStatusPrivacy(mode, jids)
      .then((p) => onSaved(p as StatusPrivacyView))
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  }

  const options: { mode: Mode; label: string }[] = [
    { mode: "contacts", label: t("Meus contatos") },
    { mode: "except", label: t("Meus contatos, exceto…") },
    { mode: "only", label: t("Compartilhar só com…") },
  ];
  return (
    <div role="dialog" aria-label={t("Privacidade do status")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl">
        <h2 className="m-0 text-lg font-semibold">{t("Privacidade do status")}</h2>
        <p className="m-0 text-muted">{t("Quem vê os status que você publicar daqui em diante. A mudança vale também no celular.")}</p>
        <div role="radiogroup" className="flex flex-col gap-1">
          {options.map((o) => (
            <label key={o.mode} className="flex items-center gap-2 rounded-lg px-2 py-1.5 hover:bg-surface-2">
              <input type="radio" name="status-privacy" checked={mode === o.mode} onChange={() => setMode(o.mode)} />
              <span className="flex-1">{o.label}</span>
              {o.mode !== "contacts" && mode === o.mode && (
                <button type="button" className="rounded-lg px-2 py-1 text-xs text-accent hover:bg-surface" onClick={() => setPicking(true)}>
                  {lists[o.mode].length > 0 ? plural(lists[o.mode].length, "{n} contato", "{n} contatos") : t("Escolher contatos")}
                </button>
              )}
            </label>
          ))}
        </div>
        {error && <p className="m-0 text-danger">{error}</p>}
        <div className="flex justify-end gap-2">
          <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={onClose} disabled={busy}>
            {t("Cancelar")}
          </button>
          <button
            type="button"
            disabled={busy || (mode === "only" && jids.length === 0)}
            className="rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50"
            onClick={save}
          >
            {t("Salvar")}
          </button>
        </div>
      </div>
      {picking && mode !== "contacts" && (
        <ContactPickerDialog
          title={mode === "except" ? t("Esconder meus status de…") : t("Compartilhar meus status só com…")}
          action={t("Pronto")}
          initial={lists[mode]}
          allowEmpty
          onClose={() => setPicking(false)}
          onSubmit={async (picked) => {
            setLists((l) => ({ ...l, [mode]: picked }));
            setPicking(false);
          }}
        />
      )}
    </div>
  );
}
