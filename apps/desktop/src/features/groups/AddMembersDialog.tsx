// Adicionar participantes (F03): escolher contatos, no máximo 20 por vez (o núcleo confere o limite e o ritmo).
import { useEffect, useState, type ReactNode } from "react";
import { commands, type ContactView } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { errorText, t } from "../../lib/i18n";

export const ADD_MAX = 20;

export function AddMembersDialog({
  existing,
  onClose,
  onAdd,
  title = "Adicionar participantes",
  actionLabel = "Adicionar",
  header,
  ready = true,
  layer = "z-50",
}: {
  existing: string[];
  onClose: () => void;
  onAdd: (jids: string[]) => Promise<void>;
  title?: string;
  actionLabel?: string;
  /** Conteúdo acima da busca (o nome do grupo, ao criar). */
  header?: ReactNode;
  /** Além de alguém escolhido, o que mais precisa estar pronto para confirmar. */
  ready?: boolean;
  /** Camada (a janela de chamada fica acima do resto). */
  layer?: string;
}) {
  const [query, setQuery] = useState("");
  const [list, setList] = useState<ContactView[]>([]);
  const [picked, setPicked] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void commands
      .listContacts(query.trim() || null)
      .then((l) =>
        setList(
          (l as ContactView[]).filter(
            (c) =>
              c.jid.endsWith("@s.whatsapp.net") && !existing.includes(c.jid),
          ),
        ),
      )
      .catch((e: unknown) => setError(errorText(e)));
  }, [query, existing]);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, onClose]);

  const toggle = (jid: string) =>
    setPicked((p) =>
      p.includes(jid)
        ? p.filter((x) => x !== jid)
        : p.length >= ADD_MAX
          ? p
          : [...p, jid],
    );

  async function add() {
    setBusy(true);
    setError(null);
    try {
      await onAdd(picked);
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }

  return (
    <div
      role="dialog"
      aria-label={title}
      className={`fixed inset-0 ${layer} flex items-center justify-center bg-black/50 p-6`}
    >
      <div className="flex max-h-[80vh] w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{title}</h2>
          <button
            type="button"
            aria-label={t("Fechar")}
            className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2"
            onClick={onClose}
          >
            <Icon name="close" size={18} />
          </button>
        </div>
        {header}
        <label className="flex items-center gap-2 rounded-xl bg-surface-2 px-3 py-2 text-muted">
          <Icon name="search" size={17} />
          <input
            autoFocus={!header}
            type="search"
            placeholder={t("Pesquisar nome ou número")}
            className="w-full bg-transparent text-sm text-text outline-none placeholder:text-muted"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <ul className="m-0 min-h-0 flex-1 list-none overflow-y-auto p-0">
          {list.length === 0 && (
            <li className="px-2 py-6 text-center text-sm text-muted">
              {t("Nenhum contato para adicionar.")}
            </li>
          )}
          {list.map((c) => {
            const on = picked.includes(c.jid);
            return (
              <li key={c.jid}>
                <button
                  type="button"
                  aria-pressed={on}
                  className="flex w-full items-center gap-3 rounded-xl px-2 py-2 text-left hover:bg-surface-2 disabled:opacity-50"
                  disabled={!on && picked.length >= ADD_MAX}
                  onClick={() => toggle(c.jid)}
                >
                  <Avatar id={c.jid} name={c.name} size={40} />
                  <span className="min-w-0 flex-1 truncate text-[15px]">
                    {c.name}
                  </span>
                  <span
                    className={`flex h-5 w-5 items-center justify-center rounded-full border ${on ? "border-accent bg-accent text-on-accent" : "border-border"}`}
                  >
                    {on && <Icon name="check" size={14} />}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
        {error && (
          <p className="m-0 text-sm text-danger" role="alert">
            {error}
          </p>
        )}
        <div className="flex items-center justify-between">
          <span className="text-xs text-muted">
            {picked.length}/{ADD_MAX} {t("selecionados")}
          </span>
          <button
            type="button"
            className="rounded-xl bg-accent px-4 py-2 text-sm font-medium text-on-accent disabled:opacity-50"
            disabled={busy || picked.length === 0 || !ready}
            onClick={() => void add()}
          >
            {actionLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
