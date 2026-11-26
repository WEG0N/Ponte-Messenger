// Seguir um canal pelo link (H02): colar o link, ver o canal e seguir.
import { useEffect, useState } from "react";
import { commands, type ChannelPreview } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { currentLang, t } from "../../lib/i18n";

export function FollowChannelDialog({ onClose, onFollowed }: { onClose: () => void; onFollowed: (jid: string) => void }) {
  const [link, setLink] = useState("");
  const [preview, setPreview] = useState<ChannelPreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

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
      setPreview(await commands.channelPreview(link));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function follow() {
    if (!preview) return;
    setBusy(true);
    setError(null);
    try {
      if (!preview.following) await commands.followChannel(preview.jid);
      onFollowed(preview.jid);
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  }

  return (
    <div role="dialog" aria-label={t("Seguir canal")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{t("Seguir canal pelo link")}</h2>
          <button type="button" aria-label={t("Fechar")} className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2" onClick={onClose}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <form className="flex gap-2" onSubmit={(e) => void look(e)}>
          <input
            autoFocus
            placeholder="https://whatsapp.com/channel/…"
            className="min-w-0 flex-1 rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent"
            value={link}
            onChange={(e) => (setLink(e.target.value), setPreview(null))}
          />
          <button type="submit" disabled={busy || !link.trim()} className="rounded-lg px-3 py-2 font-medium text-accent hover:bg-surface-2 disabled:opacity-50">
            {t("Ver canal")}
          </button>
        </form>
        {preview && (
          <div className="flex flex-col items-center gap-2 rounded-xl bg-surface-2 p-4 text-center">
            <Avatar id={preview.jid} name={preview.name} size={72} />
            <div className="text-base font-medium">{preview.name}</div>
            <div className="text-xs text-muted">{(preview.followers ?? 0).toLocaleString(currentLang())} {t("seguidores")}{preview.verified ? t(" · verificado") : ""}</div>
            {preview.description && <p className="m-0 line-clamp-4 whitespace-pre-wrap text-muted">{preview.description}</p>}
            <button type="button" disabled={busy} className="mt-1 rounded-xl bg-accent px-4 py-2 font-medium text-on-accent disabled:opacity-50" onClick={() => void follow()}>
              {preview.following ? t("Abrir canal") : t("Seguir")}
            </button>
          </div>
        )}
        {error && (
          <p className="m-0 text-danger" role="alert">
            {error}
          </p>
        )}
      </div>
    </div>
  );
}
