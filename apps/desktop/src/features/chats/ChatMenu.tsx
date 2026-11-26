// Menu de ações de uma conversa (B02–B06). Cada item chama `chatAction` no núcleo, que envia ao WhatsApp
// (sincroniza com o celular) e grava no banco local. Ações destrutivas pedem confirmação.
import { useEffect, useRef, useState } from "react";
import { commands, type ChatAction, type ChatSummary } from "../../lib/ipc/bindings";
import { isMuted, MUTE_OPTIONS } from "../../lib/format";

type Confirm = { action: ChatAction; title: string; text: string } | null;

export function ChatMenu({ chat, onClose, onError }: { chat: ChatSummary; onClose: () => void; onError: (e: string) => void }) {
  const [confirm, setConfirm] = useState<Confirm>(null);
  const [muteOpen, setMuteOpen] = useState(false);
  const [blocking, setBlocking] = useState(false);
  const [busy, setBusy] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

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
      onClose();
    } catch (e) {
      onError(String(e));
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
          <p className="m-0 font-medium">Bloquear {chat.title}?</p>
          <p className="m-0 text-muted">Contatos bloqueados não podem ligar nem mandar mensagens. A conversa continua na lista.</p>
          <div className="flex gap-3">
            <button
              type="button"
              className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white"
              disabled={busy}
              onClick={() => {
                setBusy(true);
                void commands
                  .setBlocked(chat.jid, true)
                  .catch((e: unknown) => onError(String(e)))
                  .finally(onClose);
              }}
            >
              Bloquear
            </button>
            <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={() => setBlocking(false)}>
              Cancelar
            </button>
          </div>
        </div>
      ) : confirm ? (
        <div className="flex flex-col gap-2 px-4 py-2 text-sm">
          <p className="m-0 font-medium">{confirm.title}</p>
          <p className="m-0 text-muted">{confirm.text}</p>
          <div className="flex gap-3">
            <button type="button" className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white" disabled={busy} onClick={() => void run(confirm.action)}>
              Confirmar
            </button>
            <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={() => setConfirm(null)}>
              Cancelar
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
              Silenciar por {o.label.toLowerCase()}
            </button>
          ))}
          <button type="button" className={item} onClick={() => setMuteOpen(false)}>
            Voltar
          </button>
        </>
      ) : (
        <>
          <button type="button" role="menuitem" className={item} disabled={busy} onClick={() => void run({ kind: "pin", pinned: !chat.pinned })}>
            {chat.pinned ? "Desafixar conversa" : "Fixar conversa"}
          </button>
          <button type="button" role="menuitem" className={item} disabled={busy} onClick={() => void run({ kind: "archive", archived: !chat.archived })}>
            {chat.archived ? "Desarquivar" : "Arquivar"}
          </button>
          {muted ? (
            <button type="button" role="menuitem" className={item} disabled={busy} onClick={() => void run({ kind: "mute", until_ms: 0 })}>
              Reativar som
            </button>
          ) : (
            <button type="button" role="menuitem" className={item} onClick={() => setMuteOpen(true)}>
              Silenciar…
            </button>
          )}
          <button type="button" role="menuitem" className={item} disabled={busy} onClick={() => void run({ kind: "mark_read", read: unread })}>
            {unread ? "Marcar como lida" : "Marcar como não lida"}
          </button>
          <button
            type="button"
            role="menuitem"
            className={item}
            onClick={() =>
              setConfirm({ action: { kind: "clear" }, title: "Limpar conversa?", text: "As mensagens somem deste computador e do celular. A conversa continua na lista." })
            }
          >
            Limpar conversa
          </button>
          <button
            type="button"
            role="menuitem"
            className={`${item} text-danger`}
            onClick={() =>
              setConfirm({ action: { kind: "delete" }, title: "Apagar conversa?", text: "A conversa e as mensagens somem deste computador e do celular." })
            }
          >
            Apagar conversa
          </button>
          {chat.jid.endsWith("@s.whatsapp.net") && (
            <button type="button" role="menuitem" className={`${item} text-danger`} onClick={() => setBlocking(true)}>
              Bloquear contato
            </button>
          )}
        </>
      )}
    </div>
  );
}
