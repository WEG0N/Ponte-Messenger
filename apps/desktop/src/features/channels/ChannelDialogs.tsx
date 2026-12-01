// Criar e editar canal (H05): nome, descrição e, ao editar, foto e apagar (só o dono).
import { useEffect, useRef, useState } from "react";
import { commands, type ChannelView } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { squareJpeg } from "../../lib/profile";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";

function useEscape(busy: boolean, onClose: () => void) {
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, onClose]);
}

function Fields({ name, setName, description, setDescription }: { name: string; setName: (s: string) => void; description: string; setDescription: (s: string) => void }) {
  return (
    <>
      <label className="flex flex-col gap-1">
        <span className="text-xs text-muted">{t("Nome do canal")}</span>
        <input autoFocus value={name} maxLength={100} className="rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent" onChange={(e) => setName(e.target.value)} />
      </label>
      <label className="flex flex-col gap-1">
        <span className="text-xs text-muted">{t("Descrição (opcional)")}</span>
        <textarea value={description} maxLength={2048} rows={3} className="resize-none rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent" onChange={(e) => setDescription(e.target.value)} />
      </label>
    </>
  );
}

export function CreateChannelDialog({ onClose, onCreated }: { onClose: () => void; onCreated: (jid: string) => void }) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEscape(busy, onClose);

  function create(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    void commands
      .createChannel(name, description)
      .then(onCreated, (err: unknown) => {
        setError(errorText(err));
        setBusy(false);
      });
  }

  return (
    <div role="dialog" aria-label={t("Criar canal")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <form className="flex w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl" onSubmit={create}>
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{t("Criar canal")}</h2>
          <button type="button" aria-label={t("Fechar")} className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2" onClick={onClose} disabled={busy}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <p className="m-0 text-xs text-muted">{t("Canais são públicos: qualquer pessoa com o link vê as publicações. Os seguidores não veem o seu número.")}</p>
        <Fields name={name} setName={setName} description={description} setDescription={setDescription} />
        {error && <p className="m-0 text-xs text-danger" role="alert">{error}</p>}
        <div className="flex justify-end gap-2">
          <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={onClose} disabled={busy}>
            {t("Cancelar")}
          </button>
          <button type="submit" disabled={busy || !name.trim()} className="rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50">
            {busy ? t("Criando…") : t("Criar")}
          </button>
        </div>
      </form>
    </div>
  );
}

export function EditChannelDialog({ channel, onClose, onDeleted }: { channel: ChannelView; onClose: () => void; onDeleted: () => void }) {
  const [name, setName] = useState(channel.name);
  const [description, setDescription] = useState(channel.description ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [photoKey, setPhotoKey] = useState(0);
  const file = useRef<HTMLInputElement>(null);
  const owner = channel.role === "owner";
  useEscape(busy, onClose);

  const run = (p: Promise<unknown>, after?: () => void) => {
    setBusy(true);
    setError(null);
    void p
      .then(() => after?.(), (e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };

  return (
    <div role="dialog" aria-label={t("Editar canal")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <form
        className="flex w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl"
        onSubmit={(e) => {
          e.preventDefault();
          run(commands.editChannel(channel.jid, name, description), onClose);
        }}
      >
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-lg font-semibold">{t("Editar canal")}</h2>
          <button type="button" aria-label={t("Fechar")} className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-surface-2" onClick={onClose} disabled={busy}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <div className="flex items-center gap-3">
          <Avatar key={photoKey} id={channel.jid} name={channel.name} size={56} />
          <button type="button" disabled={busy} className="rounded-lg px-2 py-1 text-xs text-accent hover:bg-surface-2 disabled:opacity-50" onClick={() => file.current?.click()}>
            {t("Trocar foto")}
          </button>
          <button type="button" disabled={busy} className="rounded-lg px-2 py-1 text-xs text-danger hover:bg-surface-2 disabled:opacity-50" onClick={() => run(commands.setChannelPhoto(channel.jid, null), () => setPhotoKey((k) => k + 1))}>
            {t("Remover foto")}
          </button>
          <input
            ref={file}
            type="file"
            accept="image/jpeg,image/png,image/webp"
            className="hidden"
            onChange={(e) => {
              const f = e.target.files?.[0];
              e.target.value = "";
              if (f) run(squareJpeg(f).then((jpg) => commands.setChannelPhoto(channel.jid, Array.from(jpg))), () => setPhotoKey((k) => k + 1));
            }}
          />
        </div>
        <Fields name={name} setName={setName} description={description} setDescription={setDescription} />
        {error && <p className="m-0 text-xs text-danger" role="alert">{error}</p>}
        <div className="flex items-center justify-between gap-2">
          {owner ? (
            <button type="button" disabled={busy} className="rounded-lg px-2 py-1.5 text-danger hover:bg-surface-2 disabled:opacity-50" onClick={() => setConfirmDelete(true)}>
              {t("Apagar canal")}
            </button>
          ) : (
            <span />
          )}
          <div className="flex gap-2">
            <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={onClose} disabled={busy}>
              {t("Cancelar")}
            </button>
            <button type="submit" disabled={busy || !name.trim()} className="rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50">
              {t("Salvar")}
            </button>
          </div>
        </div>
        {confirmDelete && (
          <div className="flex flex-col gap-2 rounded-xl border border-danger/40 p-3">
            <p className="m-0 font-medium">{t("Apagar {0}?", { 0: channel.name })}</p>
            <p className="m-0 text-xs text-muted">{t("O canal some para todos os seguidores, com todas as publicações. Não dá para desfazer.")}</p>
            <div className="flex justify-end gap-2">
              <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={() => setConfirmDelete(false)} disabled={busy}>
                {t("Cancelar")}
              </button>
              <button type="button" disabled={busy} className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white disabled:opacity-50" onClick={() => run(commands.deleteChannel(channel.jid), onDeleted)}>
                {t("Apagar canal")}
              </button>
            </div>
          </div>
        )}
      </form>
    </div>
  );
}
