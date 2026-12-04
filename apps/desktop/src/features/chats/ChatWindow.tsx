// Janela separada de uma conversa (`index.html#chat=<conversa>`): só a conversa, com o tema, o zoom e o bloqueio do
// app. Abrir outra conversa a partir dela (um grupo em comum, uma resposta em particular) abre outra janela separada.
import { lazy, Suspense, useEffect, useState } from "react";
import { commands, type ChatSummary } from "../../lib/ipc/bindings";
import { useAppearance } from "../../lib/theme";
import { usePreferences } from "../../lib/prefs";
import { useLock } from "../../lib/lock";
import { errorText, t } from "../../lib/i18n";
import { LockScreen } from "../lock/LockScreen";

const Conversation = lazy(() => import("./Conversation").then((m) => ({ default: m.Conversation })));

/** A conversa pedida no endereço da janela, se for uma janela separada. */
export function popoutChat(hash: string = location.hash): string | null {
  if (!hash.startsWith("#chat=")) return null;
  const jid = decodeURIComponent(hash.slice("#chat=".length));
  return /^[\w.:-]+@[\w.-]+$/.test(jid) ? jid : null;
}

const openWindow = (c: { jid: string; title: string }) => void commands.openChatWindow(c.jid, c.title).catch(() => {});

export function ChatWindow({ jid }: { jid: string }) {
  useAppearance();
  usePreferences();
  const lock = useLock();
  const [chat, setChat] = useState<ChatSummary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const locked = lock?.locked ?? false;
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
    <div className="h-full">
      <Suspense fallback={null}>
        <Conversation
          chat={chat}
          onOpenChat={(j) => openWindow({ jid: j, title: "" })}
          onReplyPrivately={(to) => openWindow({ jid: to, title: "" })}
        />
      </Suspense>
    </div>
  );
}
