// Entrar com link de convite (F06): colar o link, ver o grupo e entrar. Com aprovação ligada, o pedido fica
// aguardando um administrador (F07).
import { useEffect, useState } from "react";
import { commands, type ChatSummary, type InviteView } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { plural, t } from "../../lib/i18n";

export function JoinGroupDialog({ onClose, onJoined }: { onClose: () => void; onJoined: (c: ChatSummary) => void }) {
  const [link, setLink] = useState("");
  const [preview, setPreview] = useState<InviteView | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState(false);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, onClose]);

  async function look(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    setPreview(null);
    try {
      setPreview(await commands.invitePreview(link));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function join() {
    setBusy(true);
    setError(null);
    try {
      if (preview?.already_member) {
        onJoined(await commands.openChat(preview.jid));
        return;
      }
      const r = await commands.joinGroup(link);
      if (r.pending) setPending(true);
      else if (r.chat) onJoined(r.chat);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div role="dialog" aria-label={t("Entrar com link de convite")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{t("Entrar com link de convite")}</h2>
          <button type="button" aria-label={t("Fechar")} className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2" onClick={onClose}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <form className="flex gap-2" onSubmit={(e) => void look(e)}>
          <input
            autoFocus
            placeholder="https://chat.whatsapp.com/…"
            className="min-w-0 flex-1 rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent"
            value={link}
            onChange={(e) => {
              setLink(e.target.value);
              setPreview(null);
              setPending(false);
            }}
          />
          <button type="submit" disabled={busy || !link.trim()} className="rounded-lg px-3 py-2 font-medium text-accent hover:bg-surface-2 disabled:opacity-50">
            {t("Ver grupo")}
          </button>
        </form>
        {preview && (
          <div className="flex flex-col items-center gap-2 rounded-xl bg-surface-2 p-4 text-center">
            <Avatar id={preview.jid} name={preview.subject ?? "Grupo"} size={72} group />
            <div className="text-base font-medium">{preview.subject ?? t("Grupo sem nome")}</div>
            <div className="text-xs text-muted">
              {t("Grupo ·")} {plural(preview.size ?? 0, "{n} participante", "{n} participantes")}
            </div>
            {preview.description && <p className="m-0 line-clamp-4 whitespace-pre-wrap text-muted">{preview.description}</p>}
            {pending ? (
              <p className="m-0 font-medium text-accent">{t("Pedido enviado. Um administrador precisa aprovar a sua entrada.")}</p>
            ) : (
              <button type="button" disabled={busy} className="mt-1 rounded-xl bg-accent px-4 py-2 font-medium text-on-accent disabled:opacity-50" onClick={() => void join()}>
                {preview.already_member ? t("Abrir conversa") : preview.approval ? t("Pedir para entrar") : t("Entrar no grupo")}
              </button>
            )}
          </div>
        )}
        {error && (
          <p className="m-0 text-danger" role="alert">
            {error}
          </p>
        )}
        <p className="m-0 text-xs text-muted">{t("Só entre em grupos de quem você conhece: entrar em muitos grupos de desconhecidos pode levar o WhatsApp a restringir a conta.")}</p>
      </div>
    </div>
  );
}
