// Lista de conversas (B01, B07, B03): virtualizada, com busca, filtros, arquivadas e menu de ações.
import { useCallback, useEffect, useState } from "react";
import { Virtuoso } from "react-virtuoso";
import { commands, events, type ChatFilter, type ChatList as Data, type ChatSummary } from "../../lib/ipc/bindings";
import { formatChatTime, isMuted } from "../../lib/format";
import { plainText } from "../../lib/formatting";
import { activityLabel, useActivity } from "../../lib/activity";
import { Icon } from "../../ui/Icon";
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
  // Em grupos, o autor aparece; nas diretas, o ícone de entrega já diz que é sua.
  return m.from_me && c.kind === "group" ? `Você: ${p}` : p;
}

function Row({ chat, selected, onOpen, onError }: { chat: ChatSummary; selected: boolean; onOpen: () => void; onError: (e: string) => void }) {
  const [menu, setMenu] = useState(false);
  const muted = isMuted(chat.muted_until_ms);
  const badge = chat.unread > 0 ? String(chat.unread) : chat.marked_unread ? "" : null;
  const activity = useActivity(chat.jid);
  const last = chat.last_message;
  return (
    <div className="px-2">
      <div
        className={`group relative flex h-[72px] cursor-pointer items-center gap-3 rounded-xl px-2.5 transition-colors ${
          selected ? "bg-accent-soft" : "hover:bg-surface-2"
        }`}
        onClick={onOpen}
        onContextMenu={(e) => {
          e.preventDefault();
          setMenu(true);
        }}
        role="button"
        tabIndex={0}
        aria-label={`Conversa com ${chat.title}`}
        aria-current={selected ? "true" : undefined}
        onKeyDown={(e) => e.key === "Enter" && onOpen()}
      >
        <Avatar id={chat.jid} name={chat.title} size={48} group={chat.kind === "group"} />
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline justify-between gap-2">
            <span className={`truncate text-[15px] ${badge != null ? "font-semibold" : "font-medium"}`}>{chat.title}</span>
            <span className={`shrink-0 text-xs ${badge != null && !muted ? "font-semibold text-accent" : "text-muted"}`}>
              {formatChatTime(chat.last_activity_ms)}
            </span>
          </div>
          <div className="mt-0.5 flex items-center justify-between gap-2">
            {activity ? (
              <span className="truncate text-[13px] font-medium text-accent">{activityLabel(activity)}</span>
            ) : (
              <span className="flex min-w-0 items-center gap-1 text-[13px] text-muted">
                {last?.from_me && last.status && <StatusIcon status={last.status} failed={last.failed} />}
                <span className="truncate">{preview(chat)}</span>
              </span>
            )}
            <span className="flex shrink-0 items-center gap-1 text-muted">
              {muted && <Icon name="muted" size={15} aria-label="Silenciada" role="img" />}
              {chat.pinned && <Icon name="pin" size={15} aria-label="Fixada" role="img" />}
              {badge != null && (
                <span
                  className={`inline-flex h-5 min-w-5 items-center justify-center rounded-full px-1.5 text-[11px] font-semibold ${
                    muted ? "bg-muted/70 text-surface" : "bg-accent text-on-accent"
                  }`}
                  aria-label={badge ? `${badge} não lidas` : "marcada como não lida"}
                >
                  {badge}
                </span>
              )}
              <button
                type="button"
                className={`flex h-7 w-7 items-center justify-center rounded-lg hover:bg-surface hover:text-text ${menu ? "" : "opacity-0 group-hover:opacity-100 focus:opacity-100"}`}
                aria-label="Ações da conversa"
                onClick={(e) => {
                  e.stopPropagation();
                  setMenu((m) => !m);
                }}
              >
                <Icon name="more" size={18} />
              </button>
            </span>
          </div>
        </div>
        {menu && <ChatMenu chat={chat} onClose={() => setMenu(false)} onError={onError} />}
      </div>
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
      <header className="flex flex-col gap-3 px-4 pb-2 pt-5">
        {archived ? (
          <button type="button" className="flex items-center gap-2 self-start text-xl font-semibold" onClick={() => setFilter("all")}>
            <Icon name="back" size={20} />
            Arquivadas
          </button>
        ) : (
          <h1 className="m-0 text-xl font-semibold">Conversas</h1>
        )}
        <label className="flex items-center gap-2 rounded-xl bg-surface-2 px-3 py-2 text-muted focus-within:ring-2 focus-within:ring-accent/40">
          <Icon name="search" size={17} />
          <input
            type="search"
            placeholder="Pesquisar conversas"
            aria-label="Pesquisar conversas"
            className="w-full bg-transparent text-sm text-text outline-none placeholder:text-muted"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        {!archived && (
          <div className="flex gap-1.5" role="tablist">
            {FILTERS.map((f) => (
              <button
                key={f.id}
                type="button"
                role="tab"
                aria-selected={filter === f.id}
                className={`rounded-full px-3 py-1 text-[13px] transition-colors ${
                  filter === f.id ? "bg-accent font-medium text-on-accent" : "bg-surface-2 text-muted hover:text-text"
                }`}
                onClick={() => setFilter(f.id)}
              >
                {f.label}
                {f.id === "unread" && data && data.unread_chats > 0 ? ` ${data.unread_chats}` : ""}
              </button>
            ))}
          </div>
        )}
        {progress != null && (
          <div className="text-xs text-muted" aria-live="polite">
            Sincronizando o histórico… {progress}%
            <div className="mt-1 h-1 overflow-hidden rounded-full bg-surface-2">
              <div className="h-1 rounded-full bg-accent transition-[width]" style={{ width: `${progress}%` }} />
            </div>
          </div>
        )}
      </header>
      {!archived && data && data.archived_count > 0 && (
        <div className="px-2">
          <button
            type="button"
            className="flex w-full items-center gap-3 rounded-xl px-2.5 py-2.5 text-left text-sm hover:bg-surface-2"
            onClick={() => setFilter("archived")}
          >
            <span className="flex h-12 w-12 items-center justify-center text-accent">
              <Icon name="archive" size={22} />
            </span>
            <span className="flex-1 font-medium">Arquivadas</span>
            <span className="text-xs text-muted">{data.archived_count}</span>
          </button>
        </div>
      )}
      {error && <p className="px-4 text-sm text-danger">{error}</p>}
      {data && data.chats.length === 0 && (
        <p className="px-6 py-10 text-center text-sm text-muted">
          {query ? "Nenhuma conversa encontrada." : archived ? "Nenhuma conversa arquivada." : "Suas conversas aparecem aqui depois da sincronização."}
        </p>
      )}
      {data && data.chats.length > 0 && (
        <Virtuoso
          className="flex-1"
          data={data.chats}
          computeItemKey={(_, c) => c.jid}
          itemContent={(_, c) => <Row chat={c} selected={c.jid === selected} onOpen={() => onOpen(c)} onError={setError} />}
        />
      )}
    </div>
  );
}
