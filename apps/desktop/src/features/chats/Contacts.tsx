// Contatos sincronizados do celular (E01, E02). Abrir só é possível para quem já tem conversa;
// iniciar conversa nova (B13) depende do envio para quem ainda não tem conversa (etapa 5c).
import { useEffect, useState } from "react";
import { Virtuoso } from "react-virtuoso";
import { commands, events, type ContactView } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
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
      <header className="flex flex-col gap-3 px-4 pb-3 pt-5">
        <h1 className="m-0 text-xl font-semibold">Contatos</h1>
        <label className="flex items-center gap-2 rounded-xl bg-surface-2 px-3 py-2 text-muted focus-within:ring-2 focus-within:ring-accent/40">
          <Icon name="search" size={17} />
          <input
            type="search"
            placeholder="Nome ou número"
            aria-label="Pesquisar contatos"
            className="w-full bg-transparent text-sm text-text outline-none placeholder:text-muted"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
      </header>
      {error && <p className="px-4 text-sm text-danger">{error}</p>}
      {list && list.length === 0 && (
        <p className="px-6 py-10 text-center text-sm text-muted">
          {query ? "Nenhum contato encontrado." : "Os contatos do celular aparecem aqui depois da sincronização."}
        </p>
      )}
      {list && list.length > 0 && (
        <Virtuoso
          className="flex-1"
          data={list}
          computeItemKey={(_, c) => c.jid}
          itemContent={(_, c) => {
            const body = (
              <>
                <Avatar id={c.jid} name={c.name} size={42} />
                <div className="min-w-0 flex-1 text-left">
                  <div className="truncate text-[15px] font-medium">{c.name}</div>
                  {c.push_name && <div className="truncate text-xs text-muted">~{c.push_name}</div>}
                </div>
                {c.has_chat && <Icon name="chats" size={17} className="text-muted" />}
              </>
            );
            return (
              <div className="px-2">
                {c.has_chat ? (
                  <button
                    type="button"
                    className="flex h-[60px] w-full items-center gap-3 rounded-xl px-2.5 hover:bg-surface-2"
                    onClick={() => onOpenChat(c.jid)}
                    title="Abrir conversa"
                  >
                    {body}
                  </button>
                ) : (
                  <div className="flex h-[60px] items-center gap-3 px-2.5">{body}</div>
                )}
              </div>
            );
          }}
        />
      )}
    </div>
  );
}
