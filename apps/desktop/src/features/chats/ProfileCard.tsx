// Cartão de perfil (como no app oficial): clicar na foto de uma conversa da lista mostra a foto grande, o nome e
// atalhos para mensagem, chamada de voz, chamada de vídeo e os dados do contato ou do grupo.
import { useEffect } from "react";
import { commands, type ChatSummary } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { requestInfo } from "../../lib/infoRequest";
import { Icon } from "../../ui/Icon";
import { Avatar } from "./Avatar";

export function ProfileCard({
  chat,
  at,
  onOpen,
  onClose,
  onError,
}: {
  chat: ChatSummary;
  /** Canto de onde o cartão sai (a foto clicada), em pixels da janela. */
  at: { x: number; y: number };
  onOpen: () => void;
  onClose: () => void;
  onError: (e: string) => void;
}) {
  const group = chat.kind === "group";
  const direct = chat.jid.endsWith("@s.whatsapp.net");
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [onClose]);
  const top = Math.max(8, Math.min(at.y, window.innerHeight - 380));
  const left = Math.max(8, Math.min(at.x, window.innerWidth - 300));
  const call = (video: boolean) => {
    onClose();
    void commands.startCall(chat.jid, video).catch((e: unknown) => onError(errorText(e)));
  };
  const action = "flex flex-1 flex-col items-center gap-1 rounded-lg px-1 py-2 text-xs text-accent hover:bg-surface-2";
  return (
    // O cartão fica dentro da linha da conversa: cliques e teclas não podem subir até ela (abririam a conversa).
    <div
      className="fixed inset-0 z-40"
      onClick={(e) => {
        e.stopPropagation();
        onClose();
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") onClose();
      }}
    >
      <div
        role="dialog"
        aria-label={t("Perfil de {0}", { 0: chat.title })}
        className="absolute flex w-[288px] flex-col overflow-hidden rounded-2xl border border-border bg-surface shadow-2xl"
        style={{ top, left }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex justify-center bg-surface-2 py-5">
          <Avatar id={chat.jid} name={chat.title} size={168} group={group} />
        </div>
        <div className="flex flex-col gap-0.5 px-4 pt-3">
          <span className="truncate text-base font-semibold">{chat.title}</span>
          {direct && <span className="truncate text-xs text-muted">{"+" + chat.jid.split("@")[0]}</span>}
        </div>
        <div className="flex gap-1 p-2">
          <button
            type="button"
            className={action}
            autoFocus
            onClick={() => {
              onClose();
              onOpen();
            }}
          >
            <Icon name="chats" size={20} />
            {t("Mensagem")}
          </button>
          {direct && (
            <>
              <button type="button" className={action} onClick={() => call(false)}>
                <Icon name="phone" size={20} />
                {t("Voz")}
              </button>
              <button type="button" className={action} onClick={() => call(true)}>
                <Icon name="video" size={20} />
                {t("Vídeo")}
              </button>
            </>
          )}
          {(direct || group) && (
            <button
              type="button"
              className={action}
              onClick={() => {
                onClose();
                requestInfo(chat.jid);
                onOpen();
              }}
            >
              <Icon name="info" size={20} />
              {t("Dados")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
