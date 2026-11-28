// Encaminhar (C05): escolher até 5 conversas, como no app oficial (o núcleo também confere o limite).
import { useEffect, useState } from "react";
import { commands, type ChatList, type ChatSummary } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { Avatar } from "./Avatar";
import { errorText, t } from "../../lib/i18n";

export const FORWARD_MAX = 5;

/** `ids`: uma mensagem, ou várias da seleção múltipla (C22), encaminhadas na ordem da conversa. */
export function ForwardDialog({ chat, ids, onClose }: { chat: string; ids: string[]; onClose: () => void }) {
  const [query, setQuery] = useState("");
  const [chats, setChats] = useState<ChatSummary[]>([]);
  const [picked, setPicked] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void commands
      .listChats("all", query.trim() || null, 200, null)
      .then((l) => setChats((l as ChatList).chats))
      .catch((e: unknown) => setError(errorText(e)));
  }, [query]);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, onClose]);

  const toggle = (jid: string) =>
    setPicked((p) => (p.includes(jid) ? p.filter((x) => x !== jid) : p.length >= FORWARD_MAX ? p : [...p, jid]));

  async function send() {
    setBusy(true);
    setError(null);
    try {
      for (const id of ids) await commands.forwardMessage(chat, id, picked);
      onClose();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }

  return (
    <div role="dialog" aria-label={t("Encaminhar mensagem")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex max-h-[80vh] w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{t("Encaminhar para…")}</h2>
          <button type="button" aria-label={t("Fechar")} className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2" onClick={onClose}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <label className="flex items-center gap-2 rounded-xl bg-surface-2 px-3 py-2 text-muted">
          <Icon name="search" size={17} />
          <input
            autoFocus
            type="search"
            placeholder={t("Pesquisar conversas")}
            className="w-full bg-transparent text-sm text-text outline-none placeholder:text-muted"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <div className="min-h-0 flex-1 overflow-y-auto">
          {chats.map((c) => {
            const on = picked.includes(c.jid);
            const full = !on && picked.length >= FORWARD_MAX;
            return (
              <button
                key={c.jid}
                type="button"
                role="checkbox"
                aria-checked={on}
                disabled={full}
                className="flex w-full items-center gap-3 rounded-xl px-2 py-2 text-left hover:bg-surface-2 disabled:opacity-40"
                onClick={() => toggle(c.jid)}
              >
                <Avatar id={c.jid} name={c.title} size={36} group={c.kind === "group"} />
                <span className="min-w-0 flex-1 truncate">{c.title}</span>
                <span className={`flex h-5 w-5 items-center justify-center rounded-md border ${on ? "border-accent bg-accent text-on-accent" : "border-border"}`}>
                  {on && <Icon name="check" size={14} />}
                </span>
              </button>
            );
          })}
        </div>
        {error && <p className="m-0 text-sm text-danger">{error}</p>}
        <div className="flex items-center justify-between gap-3">
          <span className="text-xs text-muted">
            {picked.length}/{FORWARD_MAX} {t("conversas")}
          </span>
          <button
            type="button"
            className="flex items-center gap-2 rounded-xl bg-accent px-4 py-2 text-sm font-medium text-on-accent hover:bg-accent-strong disabled:opacity-50"
            disabled={busy || picked.length === 0}
            onClick={() => void send()}
          >
            <Icon name="send" size={16} />
            {t("Encaminhar")}
          </button>
        </div>
      </div>
    </div>
  );
}
