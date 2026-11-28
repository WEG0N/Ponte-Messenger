// Comunidades (G01–G06): lista à esquerda; à direita, a comunidade com o grupo de avisos primeiro e os demais grupos
// (abrir os que participo, entrar nos outros). Admins vinculam e desvinculam grupos; quem criou pode desativar.
import { useCallback, useEffect, useState } from "react";
import { commands, type CommunityDetail, type CommunityView } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { GroupPhoto } from "../groups/GroupPanel";
import { errorText, t } from "../../lib/i18n";

export function CommunityList({ selected, onSelect }: { selected: string | null; onSelect: (jid: string) => void }) {
  const [list, setList] = useState<CommunityView[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);

  const load = useCallback(() => {
    setError(null);
    void commands
      .listCommunities()
      .then((l) => setList(l as CommunityView[]))
      .catch((e: unknown) => setError(errorText(e)));
  }, []);
  useEffect(load, [load]);

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between px-4 pb-2 pt-5">
        <h1 className="m-0 text-xl font-semibold">{t("Comunidades")}</h1>
        <button type="button" aria-label={t("Nova comunidade")} title={t("Nova comunidade")} className="flex h-9 w-9 items-center justify-center rounded-xl text-muted hover:bg-surface-2 hover:text-text" onClick={() => setCreating(true)}>
          <Icon name="plus" size={20} />
        </button>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-4">
        {error && (
          <div className="px-3 py-2 text-sm">
            <p className="m-0 text-danger">{error}</p>
            <button type="button" className="mt-2 text-accent hover:underline" onClick={load}>
              {t("Tentar de novo")}
            </button>
          </div>
        )}
        {list?.length === 0 && <p className="px-4 py-8 text-center text-sm text-muted">{t("Você não participa de nenhuma comunidade.")}</p>}
        {list?.map((c) => (
          <button
            key={c.jid}
            type="button"
            className={`flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left ${selected === c.jid ? "bg-surface-2" : "hover:bg-surface-2"}`}
            onClick={() => onSelect(c.jid)}
          >
            <Avatar id={c.jid} name={c.name} size={46} group />
            <div className="min-w-0 flex-1">
              <div className="truncate text-[15px] font-medium">{c.name}</div>
              {c.size != null && <div className="text-xs text-muted">{c.size} {t("membros")}</div>}
            </div>
          </button>
        ))}
      </div>
      {creating && (
        <CreateCommunityDialog
          onClose={() => setCreating(false)}
          onCreated={(jid) => {
            setCreating(false);
            load();
            onSelect(jid);
          }}
        />
      )}
    </div>
  );
}

function CreateCommunityDialog({ onClose, onCreated }: { onClose: () => void; onCreated: (jid: string) => void }) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function create() {
    setBusy(true);
    setError(null);
    try {
      onCreated(await commands.createCommunity(name, description.trim() || null));
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }
  return (
    <div role="dialog" aria-label={t("Nova comunidade")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl">
        <h2 className="m-0 text-lg font-semibold">{t("Nova comunidade")}</h2>
        <p className="m-0 text-muted">{t("Reúna grupos sobre um mesmo tema. A comunidade já vem com um grupo de avisos, em que só admins enviam.")}</p>
        <input autoFocus maxLength={100} placeholder={t("Nome da comunidade")} className="rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent" value={name} onChange={(e) => setName(e.target.value)} />
        <textarea rows={3} maxLength={2048} placeholder={t("Descrição (opcional)")} className="resize-none rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent" value={description} onChange={(e) => setDescription(e.target.value)} />
        {error && <p className="m-0 text-danger">{error}</p>}
        <div className="flex justify-end gap-2">
          <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={onClose}>
            {t("Cancelar")}
          </button>
          <button type="button" disabled={busy || !name.trim()} className="rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50" onClick={() => void create()}>
            {t("Criar")}
          </button>
        </div>
      </div>
    </div>
  );
}

export function CommunityPage({ jid, onOpenChat, onGone }: { jid: string; onOpenChat: (jid: string) => void; onGone: () => void }) {
  const [d, setD] = useState<CommunityDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<null | { title: string; text: string; label: string; run: () => Promise<unknown> }>(null);
  const [linking, setLinking] = useState(false);
  const [newGroup, setNewGroup] = useState<string | null>(null);

  const load = useCallback(() => {
    setError(null);
    void commands
      .communityDetail(jid)
      .then((x) => setD(x as CommunityDetail))
      .catch((e: unknown) => setError(errorText(e)));
  }, [jid]);
  useEffect(() => {
    setD(null);
    load();
  }, [load]);

  const run = async (p: Promise<unknown>, ok?: string) => {
    setBusy(true);
    setError(null);
    try {
      await p;
      if (ok) setNote(ok);
      load();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  if (!d) {
    return <div className="flex h-full items-center justify-center bg-bg p-8 text-sm text-muted">{error ?? t("Carregando a comunidade…")}</div>;
  }

  return (
    <div className="flex h-full flex-col bg-bg">
      <header className="flex flex-col items-center gap-2 border-b border-border bg-surface px-6 pb-5 pt-8 text-center">
        {/* Foto da comunidade: admins trocam ou tiram, como num grupo. */}
        <GroupPhoto jid={d.jid} title={d.name} canEdit={d.i_am_admin} size={88} />
        <h2 className="m-0 text-xl font-semibold">{d.name}</h2>
        <p className="m-0 text-sm text-muted">{t("Comunidade ·")} {d.groups.length} {d.groups.length === 1 ? "grupo" : "grupos"}</p>
        {d.description && <p className="m-0 max-w-xl whitespace-pre-wrap text-sm text-muted">{d.description}</p>}
      </header>
      {(error || note) && <p className={`m-0 px-6 py-2 text-xs ${error ? "text-danger" : "text-muted"}`}>{error ?? note}</p>}
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-4">
        <ul className="m-0 flex list-none flex-col gap-1 p-0">
          {d.groups.map((g) => (
            <li key={g.jid} className="flex items-center gap-3 rounded-xl bg-surface px-3 py-2.5">
              <span className={`flex h-11 w-11 shrink-0 items-center justify-center rounded-xl ${g.announcements ? "bg-accent text-on-accent" : "bg-surface-2 text-muted"}`}>
                <Icon name={g.announcements ? "alert" : "chats"} size={20} />
              </span>
              <div className="min-w-0 flex-1">
                <div className="truncate text-[15px] font-medium">{g.announcements ? t("Avisos") : g.name}</div>
                <div className="text-xs text-muted">
                  {g.announcements ? t("Só admins enviam") : g.joined ? t("Você participa") : t("Você ainda não participa")}
                  {g.members != null ? t(" · {0} membros", { 0: g.members }) : ""}
                </div>
              </div>
              {g.joined ? (
                <button type="button" className="rounded-lg px-3 py-1.5 text-sm text-accent hover:bg-surface-2" onClick={() => onOpenChat(g.jid)}>
                  {t("Abrir")}
                </button>
              ) : (
                <button
                  type="button"
                  disabled={busy}
                  className="rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-on-accent disabled:opacity-50"
                  onClick={() =>
                    void run(
                      commands.joinCommunityGroup(d.jid, g.jid).then((r) => {
                        if (r.pending) setNote(t("Pedido enviado: um admin precisa aprovar a sua entrada."));
                        else if (r.chat) onOpenChat(g.jid);
                      }),
                    )
                  }
                >
                  {t("Entrar")}
                </button>
              )}
              {d.i_am_admin && !g.announcements && (
                <button
                  type="button"
                  aria-label={t("Desvincular {0}", { 0: g.name })}
                  title={t("Desvincular da comunidade")}
                  className="flex h-8 w-8 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-danger"
                  onClick={() =>
                    setConfirm({ title: t("Desvincular {0}?", { 0: g.name }), text: t("O grupo continua existindo, mas sai da comunidade."), label: t("Desvincular"), run: () => commands.unlinkCommunityGroup(d.jid, g.jid) })
                  }
                >
                  <Icon name="close" size={16} />
                </button>
              )}
            </li>
          ))}
        </ul>

        {d.i_am_admin && (
          <div className="mt-4">
            {newGroup == null ? (
              <button type="button" className="flex items-center gap-2 rounded-lg px-3 py-2 text-sm text-accent hover:bg-surface" onClick={() => setNewGroup("")}>
                <Icon name="plus" size={16} /> {t("Criar grupo na comunidade")}
              </button>
            ) : (
              <form
                className="flex items-center gap-2 rounded-xl bg-surface px-3 py-2"
                onSubmit={(e) => {
                  e.preventDefault();
                  void run(
                    commands.createCommunityGroup(d.jid, newGroup).then((g) => {
                      setNewGroup(null);
                      onOpenChat(g);
                    }),
                  );
                }}
              >
                <input
                  autoFocus
                  maxLength={100}
                  aria-label={t("Nome do grupo")}
                  placeholder={t("Nome do grupo")}
                  className="min-w-0 flex-1 rounded-lg border border-border bg-surface-2 px-3 py-1.5 text-sm outline-none focus:border-accent"
                  value={newGroup}
                  onChange={(e) => setNewGroup(e.target.value)}
                  onKeyDown={(e) => e.key === "Escape" && setNewGroup(null)}
                />
                <button type="button" className="rounded-lg px-3 py-1.5 text-sm hover:bg-surface-2" onClick={() => setNewGroup(null)}>
                  {t("Cancelar")}
                </button>
                <button type="submit" disabled={busy || !newGroup.trim()} className="rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-on-accent disabled:opacity-50">
                  {t("Criar")}
                </button>
              </form>
            )}
            <button type="button" className="flex items-center gap-2 rounded-lg px-3 py-2 text-sm text-accent hover:bg-surface" onClick={() => setLinking((v) => !v)} aria-expanded={linking}>
              <Icon name="plus" size={16} /> {t("Vincular um grupo meu")}
            </button>
            {linking && (
              <ul className="m-0 mt-1 flex list-none flex-col gap-1 p-0">
                {d.linkable.length === 0 && <li className="px-3 py-2 text-xs text-muted">{t("Nenhum grupo seu (como admin) para vincular. Abra os dados do grupo para atualizar.")}</li>}
                {d.linkable.map((g) => (
                  <li key={g.jid} className="flex items-center gap-3 rounded-xl bg-surface px-3 py-2">
                    <span className="min-w-0 flex-1 truncate text-sm">{g.name}</span>
                    <button type="button" disabled={busy} className="rounded-lg px-3 py-1 text-sm text-accent hover:bg-surface-2 disabled:opacity-50" onClick={() => void run(commands.linkCommunityGroup(d.jid, g.jid), `${g.name} agora faz parte da comunidade.`)}>
                      {t("Vincular")}
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}

        <div className="mt-6 flex flex-wrap gap-2 border-t border-border pt-4">
          <button
            type="button"
            className="flex items-center gap-2 rounded-lg px-3 py-2 text-sm text-danger hover:bg-surface"
            onClick={() => setConfirm({ title: t("Sair da comunidade?"), text: t("Você sai do grupo de avisos e deixa de ver os grupos da comunidade."), label: t("Sair"), run: () => commands.leaveCommunity(d.jid).then(onGone) })}
          >
            <Icon name="logout" size={16} /> {t("Sair da comunidade")}
          </button>
          {d.i_am_owner && (
            <button
              type="button"
              className="flex items-center gap-2 rounded-lg px-3 py-2 text-sm text-danger hover:bg-surface"
              onClick={() => setConfirm({ title: t("Desativar a comunidade?"), text: t("Os grupos continuam existindo, mas sem a comunidade. Isso não pode ser desfeito."), label: t("Desativar"), run: () => commands.deactivateCommunity(d.jid).then(onGone) })}
            >
              <Icon name="trash" size={16} /> {t("Desativar comunidade")}
            </button>
          )}
        </div>
      </div>
      {confirm && (
        <div role="dialog" aria-label={confirm.title} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
          <div className="flex w-full max-w-sm flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl">
            <p className="m-0 text-base font-medium">{confirm.title}</p>
            <p className="m-0 text-muted">{confirm.text}</p>
            <div className="flex justify-end gap-2">
              <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={() => setConfirm(null)}>
                {t("Cancelar")}
              </button>
              <button
                type="button"
                className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white"
                onClick={() => {
                  const c = confirm;
                  setConfirm(null);
                  void run(c.run());
                }}
              >
                {confirm.label}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
