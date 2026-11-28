// "Enviar para" do Windows (M06): os arquivos chegaram de fora; escolher a conversa leva-os para a prévia de envio
// dela (o campo de mensagem pega em `takeSharedFor`).
import { useEffect, useState } from "react";
import { commands, type ChatSummary } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { Avatar } from "./Avatar";
import { errorText, plural, t } from "../../lib/i18n";

// Arquivos esperando o campo de mensagem da conversa escolhida.
let waiting: { jid: string; paths: string[] } | null = null;

/** O campo de mensagem da conversa `jid` pega os arquivos que vieram do "Enviar para" (uma vez só). */
export function takeSharedFor(jid: string): string[] {
  if (!waiting || waiting.jid !== jid) return [];
  const p = waiting.paths;
  waiting = null;
  return p;
}

export function ShareDialog({ paths, onClose, onPick }: { paths: string[]; onClose: () => void; onPick: (jid: string) => void }) {
  const [query, setQuery] = useState("");
  const [chats, setChats] = useState<ChatSummary[]>([]);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void commands
      .listChats("all", query.trim() || null, 50, null)
      .then((l) => setChats(l.chats as ChatSummary[]))
      .catch((e: unknown) => setError(errorText(e)));
  }, [query]);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [onClose]);
  const names = paths.map((p) => p.split(/[\\/]/).pop() ?? p);
  return (
    <div role="dialog" aria-label={t("Enviar para…")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex max-h-[80vh] w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{t("Enviar para…")}</h2>
          <button type="button" aria-label={t("Fechar")} className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2" onClick={onClose}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <p className="m-0 truncate text-sm text-muted" title={names.join(", ")}>
          {plural(paths.length, "{n} arquivo", "{n} arquivos")}: {names.slice(0, 3).join(", ")}
          {names.length > 3 ? "…" : ""}
        </p>
        <label className="flex items-center gap-2 rounded-xl bg-surface-2 px-3 py-2 text-muted">
          <Icon name="search" size={17} />
          <input
            autoFocus
            type="search"
            placeholder={t("Pesquisar conversa")}
            aria-label={t("Pesquisar conversa")}
            className="w-full bg-transparent text-sm text-text outline-none placeholder:text-muted"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <div className="min-h-0 flex-1 overflow-y-auto">
          {chats.map((c) => (
            <button
              key={c.jid}
              type="button"
              className="flex w-full items-center gap-3 rounded-xl px-2 py-2 text-left hover:bg-surface-2"
              onClick={() => {
                waiting = { jid: c.jid, paths };
                onPick(c.jid);
              }}
            >
              <Avatar id={c.jid} name={c.title} size={36} group={c.kind === "group"} />
              <span className="min-w-0 flex-1 truncate text-sm">{c.title}</span>
            </button>
          ))}
          {chats.length === 0 && <p className="m-0 py-6 text-center text-sm text-muted">{t("Nenhuma conversa encontrada.")}</p>}
        </div>
        {error && <p className="m-0 text-sm text-danger">{error}</p>}
      </div>
    </div>
  );
}
