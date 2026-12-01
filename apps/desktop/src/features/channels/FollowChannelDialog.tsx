// Seguir um canal (H02, H03): pesquisar no diretório (ou ver os recomendados) ou colar o link, ver o canal e seguir.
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
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<ChannelPreview[] | null>(null);

  // Diretório (H03): ao abrir, os recomendados; depois, a busca.
  useEffect(() => {
    void search("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function search(q: string) {
    setBusy(true);
    setError(null);
    try {
      setResults(await commands.searchChannels(q));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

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
          <h2 className="m-0 text-lg font-semibold">{t("Seguir canal")}</h2>
          <button type="button" aria-label={t("Fechar")} className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2" onClick={onClose}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            setPreview(null);
            void search(query);
          }}
        >
          <input
            aria-label={t("Pesquisar canais")}
            placeholder={t("Pesquisar canais")}
            className="min-w-0 flex-1 rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <button type="submit" disabled={busy} className="rounded-lg px-3 py-2 font-medium text-accent hover:bg-surface-2 disabled:opacity-50">
            {t("Pesquisar")}
          </button>
        </form>
        {!preview && results && (
          <div className="flex max-h-64 flex-col gap-0.5 overflow-y-auto">
            {results.length === 0 && <p className="m-0 px-1 py-2 text-xs text-muted">{t("Nenhum canal encontrado.")}</p>}
            {results.map((r) => (
              <button key={r.jid} type="button" className="flex items-center gap-3 rounded-lg px-2 py-1.5 text-left hover:bg-surface-2" onClick={() => setPreview(r)}>
                <Avatar id={r.jid} name={r.name} size={36} />
                <span className="min-w-0 flex-1">
                  <span className="block truncate font-medium">{r.name}</span>
                  <span className="block truncate text-xs text-muted">
                    {(r.followers ?? 0).toLocaleString(currentLang())} {t("seguidores")}
                    {r.verified ? t(" · verificado") : ""}
                    {r.following ? t(" · seguindo") : ""}
                  </span>
                </span>
              </button>
            ))}
          </div>
        )}
        <p className="m-0 text-xs text-muted">{t("Ou cole o link de um canal:")}</p>
        <form className="flex gap-2" onSubmit={(e) => void look(e)}>
          <input
            aria-label={t("Link do canal")}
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
