// Perfil (L01, L06): foto (recortada em quadrado), nome e recado, e quantos aparelhos estão conectados. Os dados vêm
// do servidor ao abrir (precisa de conexão); gerenciar aparelhos é no celular.
import { useEffect, useRef, useState } from "react";
import { commands, type ProfileView } from "../../lib/ipc/bindings";
import { remaining, squareJpeg } from "../../lib/profile";
import { Avatar } from "../chats/Avatar";
import { errorText, plural, t } from "../../lib/i18n";

export function ProfileSettings() {
  const [p, setP] = useState<ProfileView | null>(null);
  const [name, setName] = useState("");
  const [about, setAbout] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [photoKey, setPhotoKey] = useState(0);
  const file = useRef<HTMLInputElement>(null);

  const load = () =>
    void commands
      .ownProfile()
      .then((v) => {
        setP(v);
        setName(v.name);
        setAbout(v.about ?? "");
      })
      .catch((e: unknown) => setError(errorText(e)));
  useEffect(load, []);

  const run = async (work: Promise<unknown>, done: string) => {
    setBusy(true);
    setError(null);
    setNote(null);
    try {
      await work;
      setNote(done);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  if (!p) {
    return <div className="rounded-xl bg-surface-2 p-3 text-sm text-muted">{error ? <span className="text-danger">{error}</span> : t("Carregando o perfil…")}</div>;
  }

  const input = "min-w-0 flex-1 rounded-lg bg-surface px-2 py-1.5 text-sm outline-none ring-accent focus:ring-2";
  return (
    <div className="flex flex-col gap-3 rounded-xl bg-surface-2 p-3 text-sm">
      <div className="flex items-center gap-3">
        <Avatar key={photoKey} id={p.jid} name={p.name} size={64} />
        <div className="flex flex-col gap-1">
          <button type="button" disabled={busy} className="self-start rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50" onClick={() => file.current?.click()}>
            {t("Trocar foto")}
          </button>
          <button
            type="button"
            disabled={busy}
            className="self-start rounded-lg px-3 py-1 text-xs text-danger hover:bg-surface disabled:opacity-50"
            onClick={() => void run(commands.setProfilePhoto(null).then(() => setPhotoKey((k) => k + 1)), "Foto removida.")}
          >
            {t("Remover foto")}
          </button>
        </div>
        <input
          ref={file}
          type="file"
          accept="image/jpeg,image/png,image/webp"
          className="hidden"
          onChange={(e) => {
            const f = e.target.files?.[0];
            e.target.value = "";
            if (!f) return;
            void run(
              squareJpeg(f)
                .then((jpg) => commands.setProfilePhoto(Array.from(jpg)))
                .then(() => setPhotoKey((k) => k + 1)),
              "Foto trocada.",
            );
          }}
        />
      </div>
      <form
        className="flex items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          void run(commands.setProfileName(name), "Nome salvo.");
        }}
      >
        <label className="w-16 shrink-0 font-medium" htmlFor="perfil-nome">
          {t("Nome")}
        </label>
        <input id="perfil-nome" className={input} value={name} maxLength={p.name_max * 2} onChange={(e) => setName(e.target.value)} />
        <span className={`w-8 text-right text-xs ${remaining(name, p.name_max) < 0 ? "text-danger" : "text-muted"}`}>{remaining(name, p.name_max)}</span>
        <button type="submit" disabled={busy || name.trim() === p.name || remaining(name, p.name_max) < 0 || !name.trim()} className="rounded-lg px-2 py-1 text-xs hover:bg-surface disabled:opacity-40">
          {t("Salvar")}
        </button>
      </form>
      <form
        className="flex items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          void run(commands.setAbout(about), about.trim() ? "Recado salvo." : "Recado apagado.");
        }}
      >
        <label className="w-16 shrink-0 font-medium" htmlFor="perfil-recado">
          {t("Recado")}
        </label>
        <input id="perfil-recado" className={input} value={about} placeholder={t("Sem recado")} onChange={(e) => setAbout(e.target.value)} />
        <span className={`w-8 text-right text-xs ${remaining(about, p.about_max) < 0 ? "text-danger" : "text-muted"}`}>{remaining(about, p.about_max)}</span>
        <button type="submit" disabled={busy || about.trim() === (p.about ?? "") || remaining(about, p.about_max) < 0} className="rounded-lg px-2 py-1 text-xs hover:bg-surface disabled:opacity-40">
          {t("Salvar")}
        </button>
      </form>
      <p className="m-0 text-xs text-muted">
        {p.devices > 0 ? plural(p.devices, "{n} aparelho conectado a esta conta (contando o celular). ", "{n} aparelhos conectados a esta conta (contando o celular). ") : ""}
        {t("Para ver ou desconectar aparelhos, use o celular: Configurações → Aparelhos conectados.")}
      </p>
      {note && <p className="m-0 text-xs text-ok">{note}</p>}
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}
