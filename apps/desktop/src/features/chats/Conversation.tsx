// Histórico sincronizado de uma conversa (somente leitura nesta versão; envio e interações vêm na Fase 5).
import { useCallback, useEffect, useState } from "react";
import { Virtuoso } from "react-virtuoso";
import { commands, events, type ChatSummary, type MessageView } from "../../lib/ipc/bindings";
import { formatDayLabel, formatMessageTime, sameDay } from "../../lib/format";
import { Avatar } from "./Avatar";

const PAGE = 60;

export function Conversation({ chat }: { chat: ChatSummary }) {
  const [msgs, setMsgs] = useState<MessageView[]>([]);
  const [hasMore, setHasMore] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [firstIndex, setFirstIndex] = useState(1_000_000);

  const loadLatest = useCallback(() => {
    commands
      .chatMessages(chat.jid, null, PAGE)
      .then((m) => {
        setMsgs(m as MessageView[]);
        setHasMore((m as MessageView[]).length === PAGE);
      })
      .catch((e: unknown) => setError(String(e)));
  }, [chat.jid]);

  useEffect(() => {
    setMsgs([]);
    setFirstIndex(1_000_000);
    loadLatest();
    const un = events.chatsChangedEvent.listen(() => loadLatest());
    return () => {
      void un.then((f) => f());
    };
  }, [loadLatest]);

  async function loadOlder() {
    if (!hasMore || msgs.length === 0) return;
    const older = (await commands.chatMessages(chat.jid, msgs[0]!.ts_ms, PAGE)) as MessageView[];
    setHasMore(older.length === PAGE);
    setFirstIndex((i) => i - older.length);
    setMsgs((m) => [...older, ...m]);
  }

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center gap-3 border-b border-border px-4 py-2">
        <Avatar id={chat.jid} name={chat.title} size={36} />
        <h2 className="m-0 truncate text-base font-semibold">{chat.title}</h2>
      </header>
      {error && <p className="px-4 text-sm text-danger">{error}</p>}
      {msgs.length === 0 && !error ? (
        <p className="flex-1 px-4 py-6 text-center text-sm text-muted">Nenhuma mensagem sincronizada nesta conversa.</p>
      ) : (
        <Virtuoso
          className="flex-1"
          data={msgs}
          firstItemIndex={firstIndex}
          initialTopMostItemIndex={Math.max(0, msgs.length - 1)}
          startReached={() => void loadOlder()}
          followOutput="smooth"
          computeItemKey={(_, m) => `${m.id}-${m.from_me}`}
          itemContent={(i, m) => {
            const idx = i - firstIndex;
            const prev = idx > 0 ? msgs[idx - 1] : undefined;
            const showDay = !prev || !sameDay(prev.ts_ms, m.ts_ms);
            return (
              <div className="px-4 py-0.5">
                {showDay && (
                  <div className="my-2 text-center text-xs text-muted">
                    <span className="rounded-full bg-surface px-3 py-1">{formatDayLabel(m.ts_ms)}</span>
                  </div>
                )}
                <div className={`flex ${m.from_me ? "justify-end" : "justify-start"}`}>
                  <div className={`max-w-[70%] rounded-card px-3 py-1.5 text-sm ${m.from_me ? "bg-accent text-white" : "bg-surface"}`}>
                    {!m.from_me && m.sender_name && <div className="text-xs font-semibold text-accent">{m.sender_name}</div>}
                    <span className="whitespace-pre-wrap break-words">{m.body ?? <i className="opacity-80">{m.placeholder ?? "Mensagem"}</i>}</span>
                    <span className={`ml-2 align-bottom text-[10px] ${m.from_me ? "text-white/80" : "text-muted"}`}>{formatMessageTime(m.ts_ms)}</span>
                  </div>
                </div>
              </div>
            );
          }}
        />
      )}
      <footer className="border-t border-border px-4 py-2 text-center text-xs text-muted">
        Histórico sincronizado do celular. O envio de mensagens chega na próxima versão.
      </footer>
    </div>
  );
}
