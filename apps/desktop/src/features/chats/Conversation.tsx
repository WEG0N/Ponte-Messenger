// Conversa (Fase 5): histórico, envio de texto, estado de entrega, "digitando…" e confirmação de leitura ao abrir.
import { useCallback, useEffect, useRef, useState } from "react";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import { commands, events, type ChatSummary, type MessageView } from "../../lib/ipc/bindings";
import { formatDayLabel, formatMessageTime, sameDay } from "../../lib/format";
import { activityLabel, useActivity } from "../../lib/activity";
import { Icon } from "../../ui/Icon";
import { Avatar } from "./Avatar";
import { Composer } from "./Composer";
import { RichText } from "./RichText";
import { StatusIcon } from "./StatusIcon";

const PAGE = 60;

/** A janela está visível e em foco: só então a leitura é confirmada (como no app oficial). */
function windowActive() {
  return document.visibilityState === "visible" && document.hasFocus();
}

function Bubble({ m, chat, onError }: { m: MessageView; chat: string; onError: (e: string) => void }) {
  const [retrying, setRetrying] = useState(false);
  async function retry() {
    setRetrying(true);
    try {
      await commands.retrySend(chat, m.id);
    } catch (e) {
      onError(String(e));
    } finally {
      setRetrying(false);
    }
  }
  return (
    <div className={`flex flex-col ${m.from_me ? "items-end" : "items-start"}`}>
      <div
        className={`max-w-[min(68%,560px)] px-3 pb-1.5 pt-2 text-[14.5px] leading-[1.4] shadow-[0_1px_1px_rgb(0_0_0/0.06)] ${
          m.from_me
            ? "rounded-bubble rounded-br-md bg-bubble-out text-bubble-out-text"
            : "rounded-bubble rounded-bl-md bg-bubble-in text-bubble-in-text"
        }`}
      >
        {!m.from_me && m.sender_name && <div className="mb-0.5 text-xs font-semibold text-accent">{m.sender_name}</div>}
        {m.body ? <RichText text={m.body} /> : <i className="opacity-80">{m.placeholder ?? "Mensagem"}</i>}
        <span
          className={`float-right ml-3 mt-1.5 inline-flex translate-y-0.5 items-center gap-1 text-[11px] ${
            m.from_me ? "text-bubble-out-meta" : "text-muted"
          }`}
        >
          {formatMessageTime(m.ts_ms)}
          {m.from_me && m.status && <StatusIcon status={m.status} failed={m.failed} onOut />}
        </span>
      </div>
      {m.failed && (
        <button
          type="button"
          className="mt-1 inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium text-danger hover:bg-danger/10 disabled:opacity-50"
          disabled={retrying}
          onClick={() => void retry()}
        >
          <Icon name="refresh" size={13} />
          Não enviada. Tentar de novo
        </button>
      )}
    </div>
  );
}

export function Conversation({ chat }: { chat: ChatSummary }) {
  const [msgs, setMsgs] = useState<MessageView[]>([]);
  const [hasMore, setHasMore] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [firstIndex, setFirstIndex] = useState(1_000_000);
  const list = useRef<VirtuosoHandle>(null);
  const lastMarked = useRef(0);
  const activity = useActivity(chat.jid);

  const loadLatest = useCallback(() => {
    commands
      .chatMessages(chat.jid, null, PAGE)
      .then((m) => {
        const page = m as MessageView[];
        // Página incompleta = não há mais nada antes: substitui tudo (inclusive depois de "limpar conversa").
        // Página cheia: mantém as mais antigas já carregadas pela rolagem e troca só a parte mais nova.
        setMsgs((old) => {
          if (page.length < PAGE) return page;
          const oldestNew = page[0]?.ts_ms ?? 0;
          return [...old.filter((x) => (x.ts_ms ?? 0) < oldestNew), ...page];
        });
        setHasMore((h) => h && page.length === PAGE);
      })
      .catch((e: unknown) => setError(String(e)));
  }, [chat.jid]);

  useEffect(() => {
    setMsgs([]);
    setHasMore(true);
    setFirstIndex(1_000_000);
    lastMarked.current = 0;
    loadLatest();
    const un = events.chatsChangedEvent.listen(() => loadLatest());
    return () => {
      void un.then((f) => f());
    };
  }, [loadLatest]);

  // Confirmação de leitura (B05, C13): ao abrir, quando chega mensagem nova com a janela em foco, e ao voltar
  // o foco para a janela.
  const markRead = useCallback(() => {
    const newestIncoming = msgs.reduce((t, m) => (!m.from_me && (m.ts_ms ?? 0) > t ? (m.ts_ms ?? 0) : t), 0);
    const pending = newestIncoming > lastMarked.current || (lastMarked.current === 0 && (chat.unread > 0 || chat.marked_unread));
    if (!pending || !windowActive()) return;
    lastMarked.current = Math.max(newestIncoming, 1);
    void commands.markChatRead(chat.jid).catch((e: unknown) => setError(String(e)));
  }, [msgs, chat.jid, chat.unread, chat.marked_unread]);

  useEffect(() => {
    markRead();
    window.addEventListener("focus", markRead);
    return () => window.removeEventListener("focus", markRead);
  }, [markRead]);

  async function loadOlder() {
    if (!hasMore || msgs.length === 0) return;
    const older = (await commands.chatMessages(chat.jid, msgs[0]!.ts_ms, PAGE)) as MessageView[];
    setHasMore(older.length === PAGE);
    setFirstIndex((i) => i - older.length);
    setMsgs((m) => [...older, ...m]);
  }

  return (
    <div className="flex h-full flex-col bg-chat">
      <header className="flex h-16 shrink-0 items-center gap-3 border-b border-border bg-surface px-5">
        <Avatar id={chat.jid} name={chat.title} size={40} group={chat.kind === "group"} />
        <div className="min-w-0">
          <h2 className="m-0 truncate text-base font-semibold">{chat.title}</h2>
          <p className={`m-0 truncate text-xs ${activity ? "font-medium text-accent" : "text-muted"}`}>
            {activity ? activityLabel(activity) : chat.kind === "group" ? "Grupo" : "Conversa"}
          </p>
        </div>
      </header>
      {error && (
        <p className="m-0 px-4 py-1 text-sm text-danger" role="alert">
          {error}
        </p>
      )}
      {msgs.length === 0 && !error ? (
        <div className="flex flex-1 items-center justify-center p-6">
          <p className="m-0 rounded-full bg-surface px-4 py-2 text-sm text-muted">Nenhuma mensagem nesta conversa ainda.</p>
        </div>
      ) : (
        <Virtuoso
          ref={list}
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
              <div className={`px-[6%] ${prev && prev.from_me === m.from_me && !showDay ? "pt-0.5" : "pt-2"}`}>
                {showDay && (
                  <div className="my-3 flex justify-center">
                    <span className="rounded-lg bg-surface px-3 py-1 text-xs font-medium text-muted shadow-[0_1px_1px_rgb(0_0_0/0.05)]">
                      {formatDayLabel(m.ts_ms)}
                    </span>
                  </div>
                )}
                <Bubble m={m} chat={chat.jid} onError={setError} />
              </div>
            );
          }}
        />
      )}
      <Composer chat={chat.jid} onSent={() => list.current?.scrollToIndex({ index: "LAST", behavior: "smooth" })} />
    </div>
  );
}
