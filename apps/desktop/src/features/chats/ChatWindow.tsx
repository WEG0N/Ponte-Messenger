// Janela separada de uma conversa (`index.html#chat=<conversa>`): só a conversa, com o tema, o zoom e o bloqueio do
// app. Abrir outra conversa a partir dela (um grupo em comum, uma resposta em particular) abre outra janela separada.
import { lazy, Suspense, useEffect, useState } from "react";
import { commands, type ChatSummary } from "../../lib/ipc/bindings";
import { useAppearance } from "../../lib/theme";
import { usePreferences } from "../../lib/prefs";
import { useLock } from "../../lib/lock";
import { errorText, t } from "../../lib/i18n";
import { LockScreen } from "../lock/LockScreen";
import { Icon } from "../../ui/Icon";

const Conversation = lazy(() => import("./Conversation").then((m) => ({ default: m.Conversation })));

/** A conversa pedida no endereço da janela, se for uma janela separada. */
export function popoutChat(hash: string = location.hash): string | null {
  if (!hash.startsWith("#chat=")) return null;
  const jid = decodeURIComponent(hash.slice("#chat=".length));
  return /^[\w.:-]+@[\w.-]+$/.test(jid) ? jid : null;
}

const openWindow = (c: { jid: string; title: string }) => void commands.openChatWindow(c.jid, c.title).catch(() => {});

/** "Sempre por cima" (0.1.14), lembrado por conversa neste computador. */
const topKey = (jid: string) => `ponte.sempre-por-cima.${jid}`;
export function savedOnTop(jid: string, store: Pick<Storage, "getItem"> = localStorage): boolean {
  try {
    return store.getItem(topKey(jid)) === "1";
  } catch {
    return false;
  }
}

function useOnTop(jid: string): [boolean, () => void] {
  const [on, setOn] = useState(() => savedOnTop(jid));
  useEffect(() => {
    void commands.setWindowOnTop(on).catch(() => {});
    try {
      if (on) localStorage.setItem(topKey(jid), "1");
      else localStorage.removeItem(topKey(jid));
    } catch {
      // sem armazenamento: vale só nesta abertura
    }
  }, [jid, on]);
  return [on, () => setOn((v) => !v)];
}

export function ChatWindow({ jid }: { jid: string }) {
  useAppearance();
  usePreferences();
  const lock = useLock();
  const [chat, setChat] = useState<ChatSummary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const locked = lock?.locked ?? false;
  const [onTop, toggleTop] = useOnTop(jid);
  useEffect(() => {
    if (lock == null || locked) return;
    void commands
      .openChat(jid)
      .then((c) => {
        setChat(c as ChatSummary);
        document.title = `${(c as ChatSummary).title} · Ponte Messenger`;
      })
      .catch((e: unknown) => setError(errorText(e)));
  }, [jid, lock, locked]);
  if (lock == null) return null;
  if (locked) return <LockScreen state={lock} />;
  if (!chat) return <p className="m-0 p-6 text-sm text-muted">{error ?? t("Abrindo a conversa…")}</p>;
  return (
    <div className="flex h-full flex-col">
      <div className="flex shrink-0 justify-end border-b border-border bg-surface px-2 py-0.5">
        <button
          type="button"
          aria-pressed={onTop}
          title={onTop ? t("Deixar de ficar por cima das outras janelas") : t("Manter esta janela por cima das outras")}
          className={`inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-xs ${onTop ? "bg-accent text-on-accent" : "text-muted hover:bg-surface-2 hover:text-text"}`}
          onClick={toggleTop}
        >
          <Icon name="pin" size={13} />
          {t("Sempre por cima")}
        </button>
      </div>
      <div className="min-h-0 flex-1">
      <Suspense fallback={null}>
        <Conversation
          chat={chat}
          onOpenChat={(j) => openWindow({ jid: j, title: "" })}
          onReplyPrivately={(to) => openWindow({ jid: to, title: "" })}
        />
      </Suspense>
      </div>
    </div>
  );
}
