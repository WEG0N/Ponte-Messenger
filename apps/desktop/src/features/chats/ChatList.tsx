// Lista de conversas (B01, B07, B03): virtualizada, com busca, filtros, arquivadas e menu de ações.
import { useCallback, useEffect, useState } from "react";
import { Virtuoso } from "react-virtuoso";
import { commands, events, type ChatFilter, type ChatList as Data, type ChatSummary } from "../../lib/ipc/bindings";
import { formatChatTime, isMuted } from "../../lib/format";
import { plainText } from "../../lib/formatting";
import { activityLabel, useActivity } from "../../lib/activity";
import { Avatar } from "./Avatar";
import { ChatMenu } from "./ChatMenu";
import { StatusIcon } from "./StatusIcon";

const FILTERS: { id: ChatFilter; label: string }[] = [
  { id: "all", label: "Tudo" },
  { id: "unread", label: "Não lidas" },
  { id: "groups", label: "Grupos" },
];

function preview(c: ChatSummary): string {
  const m = c.last_message;
  if (!m) return "";
  const p = m.preview ? plainText(m.preview).replace(/\s+/g, " ") : "Mensagem";
  // Em grupos, o app oficial mostra o autor; nas diretas, o ícone de entrega já diz que é sua.
  return m.from_me && c.kind === "group" ? `Você: ${p}` : p;
}

function Row({ chat, selected, onOpen, onError }: { chat: ChatSummary; selected: boolean; onOpen: () => void; onError: (e: string) => void }) {
  const [menu, setMenu] = useState(false);
  const muted = isMuted(chat.muted_until_ms);
  const badge = chat.unread > 0 ? String(chat.unread) : chat.marked_unread ? "" : null;
  const activity = useActivity(chat.jid);
  const last = chat.last_message;
  return (
    <div
      className={`relative flex h-[72px] cursor-pointer items-center gap-3 border-b border-border px-3 ${selected ? "bg-bg" : "hover:bg-bg"}`}
      onClick={onOpen}
      onContextMenu={(e) => {
        e.preventDefault();
        setMenu(true);
      }}
      role="button"
      tabIndex={0}
      aria-label={`Conversa com ${chat.title}`}
      onKeyDown={(e) => e.key === "Enter" && onOpen()}
    >
      <Avatar id={chat.jid} name={chat.title} />
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline justify-between gap-2">
          <span className="truncate font-medium">{chat.title}</span>
          <span className={`shrink-0 text-xs ${badge != null && !muted ? "text-accent" : "text-muted"}`}>
            {formatChatTime(chat.last_activity_ms)}
          </span>
        </div>
        <div className="flex items-center justify-between gap-2">
          {activity ? (
            <span className="truncate text-sm text-accent">{activityLabel(activity)}</span>
          ) : (
            <span className="flex min-w-0 items-center gap-1 text-sm text-muted">
              {last?.from_me && last.status && <StatusIcon status={last.status} failed={last.failed} />}
              <span className="truncate">{preview(chat)}</span>
            </span>
          )}
          <span className="flex shrink-0 items-center gap-1.5 text-xs text-muted">
            {muted && <span title="Silenciada" aria-label="silenciada">🔕</span>}
            {chat.pinned && <span title="Fixada" aria-label="fixada">📌</span>}
            {badge != null && (
              <span
                className={`inline-flex min-w-5 items-center justify-center rounded-full px-1.5 text-[11px] font-semibold text-white ${muted ? "bg-muted" : "bg-accent"}`}
                aria-label={badge ? `${badge} não lidas` : "marcada como não lida"}
              >
                {badge || " "}
              </span>
            )}
            <button
              type="button"
              className="rounded px-1 text-base leading-none text-muted hover:text-text"
              aria-label="Ações da conversa"
              onClick={(e) => {
                e.stopPropagation();
                setMenu((m) => !m);
              }}
            >
              ⋯
            </button>
          </span>
        </div>
      </div>
      {menu && <ChatMenu chat={chat} onClose={() => setMenu(false)} onError={onError} />}
    </div>
  );
}

export function ChatList({ selected, onOpen }: { selected: string | null; onOpen: (c: ChatSummary) => void }) {
  const [filter, setFilter] = useState<ChatFilter>("all");
  const [query, setQuery] = useState("");
  const [data, setData] = useState<Data | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<number | null>(null);

  const load = useCallback(() => {
    commands
      .listChats(filter, query.trim() || null)
      .then((d) => setData(d as Data))
      .catch((e: unknown) => setError(String(e)));
  }, [filter, query]);

  useEffect(() => {
    load();
  }, [load]);

  useEffect(() => {
    const a = events.chatsChangedEvent.listen(() => load());
    const b = events.historySyncProgressEvent.listen((e) => {
      const p = (e.payload as { percent: number }).percent;
      setProgress(p >= 100 ? null : p);
    });
    return () => {
      void a.then((f) => f());
      void b.then((f) => f());
    };
  }, [load]);

  const archived = filter === "archived";
  return (
    <div className="flex h-full flex-col">
      <div className="flex flex-col gap-2 border-b border-border p-3">
        <input
          type="search"
          placeholder="Pesquisar conversas"
          aria-label="Pesquisar conversas"
          className="rounded-card border border-border bg-bg px-3 py-1.5 text-sm"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        {archived ? (
          <button type="button" className="self-start text-sm text-accent" onClick={() => setFilter("all")}>
            ← Voltar para as conversas
          </button>
        ) : (
          <div className="flex gap-2" role="tablist">
            {FILTERS.map((f) => (
              <button
                key={f.id}
                type="button"
                role="tab"
                aria-selected={filter === f.id}
                className={`rounded-full px-3 py-1 text-xs ${filter === f.id ? "bg-accent text-white" : "bg-bg text-muted"}`}
                onClick={() => setFilter(f.id)}
              >
                {f.label}
                {f.id === "unread" && data && data.unread_chats > 0 ? ` (${data.unread_chats})` : ""}
              </button>
            ))}
          </div>
        )}
        {progress != null && (
          <div className="text-xs text-muted" aria-live="polite">
            Sincronizando histórico… {progress}%
            <div className="mt-1 h-1 rounded bg-bg">
              <div className="h-1 rounded bg-accent" style={{ width: `${progress}%` }} />
            </div>
          </div>
        )}
      </div>
      {!archived && data && data.archived_count > 0 && (
        <button type="button" className="border-b border-border px-4 py-3 text-left text-sm hover:bg-bg" onClick={() => setFilter("archived")}>
          🗄 Arquivadas <span className="text-muted">({data.archived_count})</span>
        </button>
      )}
      {error && <p className="px-4 text-sm text-danger">{error}</p>}
      {data && data.chats.length === 0 && (
        <p className="px-4 py-6 text-center text-sm text-muted">
          {query ? "Nenhuma conversa encontrada." : archived ? "Nenhuma conversa arquivada." : "Nenhuma conversa ainda."}
        </p>
      )}
      {data && data.chats.length > 0 && (
        <Virtuoso
          className="flex-1"
          data={data.chats}
          computeItemKey={(_, c) => c.jid}
          itemContent={(_, c) => (
            <Row chat={c} selected={c.jid === selected} onOpen={() => onOpen(c)} onError={setError} />
          )}
        />
      )}
    </div>
  );
}
