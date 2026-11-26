// Aba Chamadas (J08): histórico (perdidas em destaque), ligar de novo e abrir a conversa.
import { useEffect, useState } from "react";
import { commands, events, type CallView } from "../../lib/ipc/bindings";
import { formatChatTime } from "../../lib/format";
import { outcomeLabel } from "../../lib/calls";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { CallLinks } from "./CallLinks";
import { errorText, t } from "../../lib/i18n";

export function CallHistory({ onOpenChat }: { onOpenChat: (jid: string) => void }) {
  const [list, setList] = useState<CallView[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const load = () =>
      commands
        .listCalls()
        .then((l) => setList(l as CallView[]))
        .catch((e: unknown) => setError(errorText(e)));
    void load();
    const a = events.chatsChangedEvent.listen(() => void load());
    const b = events.callStateEvent.listen(() => void load());
    return () => {
      void a.then((f) => f());
      void b.then((f) => f());
    };
  }, []);

  return (
    <div className="flex h-full flex-col">
      <header className="px-4 pb-2 pt-5">
        <h1 className="m-0 text-xl font-semibold">{t("Chamadas")}</h1>
      </header>
      <CallLinks />
      <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-4">
        {error && <p className="px-3 text-sm text-danger">{error}</p>}
        {list?.length === 0 && <p className="px-4 py-8 text-center text-sm text-muted">{t("Nenhuma chamada ainda. Ligue pelo botão de telefone no topo de uma conversa.")}</p>}
        {list?.map((c) => {
          const o = outcomeLabel(c);
          return (
            <div key={c.id} className="group flex items-center gap-3 rounded-xl px-2.5 py-2 hover:bg-surface-2">
              <button type="button" className="flex min-w-0 flex-1 items-center gap-3 text-left" onClick={() => onOpenChat(c.peer)} title={t("Abrir conversa")}>
                <Avatar id={c.peer} name={c.name} size={44} />
                <div className="min-w-0 flex-1">
                  <div className={`truncate text-[15px] font-medium ${o.missed ? "text-danger" : ""}`}>{c.name}</div>
                  <div className="flex items-center gap-1 text-xs text-muted">
                    <span aria-hidden className={o.missed ? "text-danger" : c.from_me ? "text-accent" : ""}>
                      {c.from_me ? "↗" : "↙"}
                    </span>
                    {o.text} · {formatChatTime(c.started_ms)}
                    {c.group ? t(" · grupo") : ""}
                  </div>
                </div>
              </button>
              {c.group && (
                <button
                  type="button"
                  aria-label={t("Ligar para o grupo {0}", { 0: c.name })}
                  title={t("Ligar para o grupo")}
                  className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-accent hover:bg-surface"
                  onClick={() => void commands.startGroupCall(c.group!, c.video).catch((e: unknown) => setError(errorText(e)))}
                >
                  <Icon name={c.video ? "video" : "phone"} size={18} />
                </button>
              )}
              {!c.group && c.peer.endsWith("@s.whatsapp.net") && (
                <button
                  type="button"
                  aria-label={t("Ligar para {0}", { 0: c.name })}
                  title={t("Ligar")}
                  className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-accent hover:bg-surface"
                  onClick={() => void commands.startCall(c.peer, c.video).catch((e: unknown) => setError(errorText(e)))}
                >
                  <Icon name="phone" size={18} />
                </button>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
