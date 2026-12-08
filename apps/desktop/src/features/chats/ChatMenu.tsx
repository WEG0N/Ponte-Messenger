// Menu de ações de uma conversa (B02–B06). Cada item chama `chatAction` no núcleo, que envia ao WhatsApp
// (sincroniza com o celular) e grava no banco local. Ações destrutivas pedem confirmação.
import { useEffect, useRef, useState } from "react";
import { exportChat } from "../../lib/exportChat";
import { labelColor } from "../../lib/quickReplies";
import { commands, type ChatAction, type ChatListView, type ChatSummary } from "../../lib/ipc/bindings";
import { isMuted, MUTE_OPTIONS } from "../../lib/format";
import { errorText, t } from "../../lib/i18n";
import { done } from "../../lib/undo";

type Confirm = { action: ChatAction; title: string; text: string } | null;

export function ChatMenu({ chat, onClose, onError }: { chat: ChatSummary; onClose: () => void; onError: (e: string) => void }) {
  const [confirm, setConfirm] = useState<Confirm>(null);
  const [muteOpen, setMuteOpen] = useState(false);
  const [blocking, setBlocking] = useState(false);
  const [busy, setBusy] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  // Listas personalizadas (B08): marcar em quais esta conversa está.
  const [lists, setLists] = useState<ChatListView[]>([]);
  useEffect(() => {
    void commands
      .chatLists()
      .then((l) => setLists(l as ChatListView[]))
      .catch(() => {});
  }, []);

  useEffect(() => {
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("mousedown", onDoc);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDoc);
      document.removeEventListener("keydown", onKey);
    };
  }, [onClose]);

  async function run(action: ChatAction) {
    setBusy(true);
    try {
      await commands.chatAction(chat.jid, action);
      if (action.kind === "archive" && action.archived) {
        const jid = chat.jid;
        done(t("Conversa arquivada"), () => commands.chatAction(jid, { kind: "archive", archived: false }), (e) => onError(errorText(e)));
      }
      onClose();
    } catch (e) {
      onError(errorText(e));
      onClose();
    }
  }

  const item = "flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left text-sm hover:bg-surface-2 disabled:opacity-50";
  const muted = isMuted(chat.muted_until_ms);
  const unread = chat.unread > 0 || chat.marked_unread;

  return (
    <div ref={ref} role="menu" className="absolute right-2 top-14 z-20 w-60 rounded-xl border border-border bg-surface p-1 shadow-xl"
      onClick={(e) => e.stopPropagation()}>
      {blocking ? (
        <div className="flex flex-col gap-2 px-4 py-2 text-sm">
          <p className="m-0 font-medium">{t("Bloquear")} {chat.title}?</p>
          <p className="m-0 text-muted">{t("Contatos bloqueados não podem ligar nem mandar mensagens. A conversa continua na lista.")}</p>
          <div className="flex gap-3">
            <button
              type="button"
              className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white"
              disabled={busy}
              onClick={() => {
                setBusy(true);
                void commands
                  .setBlocked(chat.jid, true)
                  .catch((e: unknown) => onError(errorText(e)))
                  .finally(onClose);
              }}
            >
              {t("Bloquear")}
            </button>
            <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={() => setBlocking(false)}>
              {t("Cancelar")}
            </button>
          </div>
        </div>
      ) : confirm ? (
        <div className="flex flex-col gap-2 px-4 py-2 text-sm">
          <p className="m-0 font-medium">{confirm.title}</p>
          <p className="m-0 text-muted">{confirm.text}</p>
          <div className="flex gap-3">
            <button type="button" className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white" disabled={busy} onClick={() => void run(confirm.action)}>
              {t("Confirmar")}
            </button>
            <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={() => setConfirm(null)}>
              {t("Cancelar")}
            </button>
          </div>
        </div>
      ) : muteOpen ? (
        <>
          {MUTE_OPTIONS.map((o) => (
            <button
              key={o.label}
              type="button"
              role="menuitem"
              className={item}
              disabled={busy}
              onClick={() => void run({ kind: "mute", until_ms: o.ms == null ? null : Date.now() + o.ms })}
            >
              {t("Silenciar por")} {o.label.toLowerCase()}
            </button>
          ))}
          <button type="button" className={item} onClick={() => setMuteOpen(false)}>
            {t("Voltar")}
          </button>
        </>
      ) : (
        <>
          <button type="button" role="menuitem" className={item} disabled={busy} onClick={() => void run({ kind: "pin", pinned: !chat.pinned })}>
            {chat.pinned ? t("Desafixar conversa") : t("Fixar conversa")}
          </button>
          <button
            type="button"
            role="menuitem"
            className={item}
            disabled={busy}
            onClick={() => {
              setBusy(true);
              void commands
                .setFavorite(chat.jid, !chat.favorite)
                .catch((e: unknown) => onError(errorText(e)))
                .finally(onClose);
            }}
          >
            {chat.favorite ? t("Remover das favoritas") : t("Adicionar às favoritas")}
          </button>
          {lists.map((l) => {
            const on = l.chats.includes(chat.jid);
            return (
              <button
                key={l.id}
                type="button"
                role="menuitemcheckbox"
                aria-checked={on}
                className={item}
                disabled={busy}
                onClick={() => {
                  setBusy(true);
                  void commands
                    .setChatInList(l.id, chat.jid, !on)
                    .catch((e: unknown) => onError(errorText(e)))
                    .finally(onClose);
                }}
              >
                <span className="w-4 text-accent">{on ? "✓" : ""}</span>
                {l.business && l.color != null && <span aria-hidden className="h-2 w-2 shrink-0 rounded-full" style={{ background: labelColor(l.color) }} />}
                {l.business ? t("Etiqueta: {0}", { 0: l.name }) : t("Lista: {0}", { 0: l.name })}
              </button>
            );
          })}
          <button
            type="button"
            role="menuitem"
            className={item}
            disabled={busy}
            onClick={() => {
              setBusy(true);
              void commands
                .setChatLocked(chat.jid, !chat.locked)
                .catch((e: unknown) => onError(errorText(e)))
                .finally(onClose);
            }}
          >
            {chat.locked ? t("Destrancar conversa") : t("Trancar conversa")}
          </button>
          <button type="button" role="menuitem" className={item} disabled={busy} onClick={() => void run({ kind: "archive", archived: !chat.archived })}>
            {chat.archived ? t("Desarquivar") : t("Arquivar")}
          </button>
          {muted ? (
            <button type="button" role="menuitem" className={item} disabled={busy} onClick={() => void run({ kind: "mute", until_ms: 0 })}>
              {t("Reativar som")}
            </button>
          ) : (
            <button type="button" role="menuitem" className={item} onClick={() => setMuteOpen(true)}>
              {t("Silenciar…")}
            </button>
          )}
          <button type="button" role="menuitem" className={item} disabled={busy} onClick={() => void run({ kind: "mark_read", read: unread })}>
            {unread ? t("Marcar como lida") : t("Marcar como não lida")}
          </button>
          {(["txt", "html", "pdf"] as const).map((f) => (
            <button
              key={f}
              type="button"
              role="menuitem"
              className={item}
              disabled={busy}
              onClick={() => {
                setBusy(true);
                void exportChat(chat.jid, chat.title, chat.kind === "group", f)
                  .catch((e: unknown) => onError(errorText(e)))
                  .finally(onClose);
              }}
            >
              {f === "txt" ? t("Exportar conversa (texto)") : f === "html" ? t("Exportar conversa (página)") : t("Salvar conversa em PDF")}
            </button>
          ))}
          <button
            type="button"
            role="menuitem"
            className={item}
            onClick={() =>
              setConfirm({ action: { kind: "clear" }, title: t("Limpar conversa?"), text: t("As mensagens somem deste computador e do celular. A conversa continua na lista.") })
            }
          >
            {t("Limpar conversa")}
          </button>
          <button
            type="button"
            role="menuitem"
            className={`${item} text-danger`}
            onClick={() =>
              setConfirm({ action: { kind: "delete" }, title: t("Apagar conversa?"), text: t("A conversa e as mensagens somem deste computador e do celular.") })
            }
          >
            {t("Apagar conversa")}
          </button>
          {chat.jid.endsWith("@s.whatsapp.net") && (
            <button type="button" role="menuitem" className={`${item} text-danger`} onClick={() => setBlocking(true)}>
              {t("Bloquear contato")}
            </button>
          )}
        </>
      )}
    </div>
  );
}
