// Contatos sincronizados do celular (E01, E02). Abrir só é possível para quem já tem conversa;
// iniciar conversa nova (B13) depende do envio de mensagens (Fase 5).
import { useEffect, useState } from "react";
import { Virtuoso } from "react-virtuoso";
import { commands, events, type ContactView } from "../../lib/ipc/bindings";
import { Avatar } from "./Avatar";

export function Contacts({ onOpenChat }: { onOpenChat: (jid: string) => void }) {
  const [query, setQuery] = useState("");
  const [list, setList] = useState<ContactView[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const load = () =>
      commands
        .listContacts(query.trim() || null)
        .then((l) => setList(l as ContactView[]))
        .catch((e: unknown) => setError(String(e)));
    load();
    const un = events.chatsChangedEvent.listen(() => load());
    return () => {
      void un.then((f) => f());
    };
  }, [query]);

  return (
    <div className="flex h-full flex-col">
      <div className="border-b border-border p-3">
        <input
          type="search"
          placeholder="Pesquisar contatos"
          aria-label="Pesquisar contatos"
          className="w-full rounded-card border border-border bg-bg px-3 py-1.5 text-sm"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </div>
      {error && <p className="px-4 text-sm text-danger">{error}</p>}
      {list && list.length === 0 && <p className="px-4 py-6 text-center text-sm text-muted">Nenhum contato encontrado.</p>}
      {list && list.length > 0 && (
        <Virtuoso
          className="flex-1"
          data={list}
          computeItemKey={(_, c) => c.jid}
          itemContent={(_, c) => {
            const body = (
              <>
                <Avatar id={c.jid} name={c.name} size={40} />
                <div className="min-w-0 text-left">
                  <div className="truncate">{c.name}</div>
                  {c.push_name && <div className="truncate text-xs text-muted">~{c.push_name}</div>}
                </div>
              </>
            );
            return c.has_chat ? (
              <button type="button" className="flex w-full items-center gap-3 border-b border-border px-3 py-2 hover:bg-bg" onClick={() => onOpenChat(c.jid)}>
                {body}
              </button>
            ) : (
              <div className="flex items-center gap-3 border-b border-border px-3 py-2">{body}</div>
            );
          }}
        />
      )}
    </div>
  );
}
