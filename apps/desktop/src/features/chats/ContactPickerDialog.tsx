// Compartilhar contatos (C24): escolher um ou mais contatos da agenda sincronizada e mandar como cartão (vCard).
import { useEffect, useState } from "react";
import { commands, type ContactView } from "../../lib/ipc/bindings";
import { togglePick } from "../../lib/cards";
import { errorText, plural, t } from "../../lib/i18n";
import { Icon } from "../../ui/Icon";
import { Avatar } from "./Avatar";

/**
 * Escolher contatos. Sem `onSubmit`, envia os escolhidos como cartões de contato em `chat` (C24); com `onSubmit`,
 * devolve a escolha (por exemplo, a lista da privacidade do status).
 */
export function ContactPickerDialog({
  chat = "",
  onClose,
  onSent,
  title,
  action,
  initial = [],
  allowEmpty = false,
  onSubmit,
}: {
  chat?: string;
  onClose: () => void;
  onSent?: () => void;
  title?: string;
  action?: string;
  initial?: string[];
  allowEmpty?: boolean;
  onSubmit?: (jids: string[]) => Promise<unknown>;
}) {
  const [query, setQuery] = useState("");
  const [list, setList] = useState<ContactView[]>([]);
  const [picked, setPicked] = useState<string[]>(initial);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void commands
      .listContacts(query.trim() || null)
      .then((l) => setList((l as ContactView[]).filter((c) => c.jid.endsWith("@s.whatsapp.net"))))
      .catch((e: unknown) => setError(errorText(e)));
  }, [query]);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, onClose]);

  function send() {
    setBusy(true);
    setError(null);
    void (onSubmit ? onSubmit(picked) : commands.sendContacts(chat, picked))
      .then(() => onSent?.())
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  }

  return (
    <div role="dialog" aria-label={title ?? t("Enviar contato")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex max-h-[80vh] w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{title ?? t("Enviar contato")}</h2>
          <button type="button" aria-label={t("Fechar")} className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2" onClick={onClose} disabled={busy}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <label className="flex items-center gap-2 rounded-xl bg-surface-2 px-3 py-2 text-muted">
          <Icon name="search" size={17} />
          <input
            autoFocus
            type="search"
            placeholder={t("Nome ou número")}
            aria-label={t("Pesquisar contatos")}
            className="w-full bg-transparent text-sm text-text outline-none placeholder:text-muted"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <div className="min-h-0 flex-1 overflow-y-auto">
          {list.length === 0 && <p className="m-0 py-6 text-center text-sm text-muted">{t("Nenhum contato encontrado.")}</p>}
          {list.map((c) => {
            const on = picked.includes(c.jid);
            return (
              <button
                key={c.jid}
                type="button"
                role="checkbox"
                aria-checked={on}
                className={`flex w-full items-center gap-3 rounded-xl px-2 py-2 text-left hover:bg-surface-2 ${on ? "bg-accent-soft" : ""}`}
                onClick={() => setPicked((p) => togglePick(p, c.jid))}
              >
                <Avatar id={c.jid} name={c.name} size={36} />
                <span className="min-w-0 flex-1 truncate text-sm">{c.name}</span>
                {on && <Icon name="check" size={16} className="text-accent" />}
              </button>
            );
          })}
        </div>
        {error && <p className="m-0 text-sm text-danger">{error}</p>}
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs text-muted">{picked.length > 0 ? plural(picked.length, "{n} escolhido", "{n} escolhidos") : ""}</span>
          <button
            type="button"
            className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-on-accent disabled:opacity-50"
            disabled={busy || (!allowEmpty && picked.length === 0)}
            onClick={send}
          >
            {!onSubmit && <Icon name="send" size={16} />} {action ?? t("Enviar")}
          </button>
        </div>
      </div>
    </div>
  );
}
