// "Dados da mensagem" num grupo (C13): quem leu, quem só recebeu e quem ainda não recebeu.
import { useEffect, useState } from "react";
import { commands, type ReceiptView } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { StatusIcon } from "../chats/StatusIcon";
import { errorText, t } from "../../lib/i18n";

export function ReceiptsDialog({
  chat,
  id,
  onClose,
}: {
  chat: string;
  id: string;
  onClose: () => void;
}) {
  const [list, setList] = useState<ReceiptView[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void commands
      .groupMessageReceipts(chat, id)
      .then((r) => setList(r as ReceiptView[]))
      .catch((e: unknown) => setError(errorText(e)));
  }, [chat, id]);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [onClose]);

  const read = (list ?? []).filter(
    (r) => r.status === "read" || r.status === "played",
  );
  const delivered = (list ?? []).filter((r) => r.status === "delivered");
  const waiting = (list ?? []).filter(
    (r) => r.status == null || r.status === "sent" || r.status === "pending",
  );

  const group = (
    title: string,
    items: ReceiptView[],
    status: "read" | "delivered" | null,
  ) =>
    items.length > 0 && (
      <section>
        <h3 className="m-0 flex items-center gap-2 px-1 pb-1 pt-3 text-xs font-medium text-muted">
          {status && <StatusIcon status={status} failed={false} />}
          {title} · {items.length}
        </h3>
        <ul className="m-0 list-none p-0">
          {items.map((r) => (
            <li
              key={r.jid}
              className="flex items-center gap-3 rounded-xl px-1 py-1.5"
            >
              <Avatar id={r.jid} name={r.name} size={36} />
              <span className="truncate text-sm">{r.name}</span>
            </li>
          ))}
        </ul>
      </section>
    );

  return (
    <div
      role="dialog"
      aria-label={t("Dados da mensagem")}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6"
    >
      <div className="flex max-h-[80vh] w-full max-w-sm flex-col gap-1 rounded-2xl bg-surface p-5 shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{t("Dados da mensagem")}</h2>
          <button
            type="button"
            aria-label={t("Fechar")}
            className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2"
            onClick={onClose}
          >
            <Icon name="close" size={18} />
          </button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto">
          {error && <p className="m-0 text-sm text-danger">{error}</p>}
          {list && list.length === 0 && (
            <p className="m-0 py-6 text-center text-sm text-muted">
              {t("Os participantes do grupo ainda não foram carregados.")}
            </p>
          )}
          {group(t("Lida por"), read, "read")}
          {group(t("Entregue a"), delivered, "delivered")}
          {group(t("Ainda não recebeu"), waiting, null)}
        </div>
      </div>
    </div>
  );
}
