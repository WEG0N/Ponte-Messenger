// Dados do grupo (Fase 8, F02–F09): nome, descrição, configurações de administrador, link de convite,
// participantes com papel e as ações permitidas. O núcleo confere cada permissão; aqui só se esconde o que não
// está ao alcance desta conta.
import { membersCsv } from "../../lib/membersCsv";
import { useEffect, useMemo, useRef, useState } from "react";
import { squareJpeg } from "../../lib/profile";
import {
  commands,
  type GroupAction,
  type GroupView,
  type MemberView,
  type RefusedMember,
  type RequestView,
} from "../../lib/ipc/bindings";
import { filterMembers, roleLabel } from "../../lib/group";
import { formatDayLabel } from "../../lib/format";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { Gallery } from "../chats/ContactPanel";
import { ChatTimerSetting } from "../chats/ChatTimer";
import { DndException } from "../chats/DndException";
import { AddMembersDialog } from "./AddMembersDialog";
import { errorText, plural, t } from "../../lib/i18n";
import { usePreferences } from "../../lib/prefs";
import { later } from "../../lib/undo";

type Confirm = {
  title: string;
  text: string;
  label: string;
  run: () => void;
} | null;

function Toggle({
  label,
  hint,
  on,
  disabled,
  onChange,
}: {
  label: string;
  hint: string;
  on: boolean;
  disabled: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <label className="flex cursor-pointer items-start gap-3 px-5 py-2.5 hover:bg-surface-2">
      <div className="min-w-0 flex-1">
        <div className="text-sm">{label}</div>
        <div className="text-xs text-muted">{hint}</div>
      </div>
      <input
        type="checkbox"
        className="mt-1 h-4 w-4 accent-[var(--accent)]"
        checked={on}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
    </label>
  );
}

/** Campo editável no lugar (nome e descrição). */
function Editable({
  value,
  placeholder,
  max,
  multiline,
  canEdit,
  onSave,
}: {
  value: string;
  placeholder: string;
  max: number;
  multiline?: boolean;
  canEdit: boolean;
  onSave: (v: string) => Promise<void>;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(value);
  const [busy, setBusy] = useState(false);
  useEffect(() => setDraft(value), [value]);
  async function save() {
    setBusy(true);
    try {
      await onSave(draft);
      setEditing(false);
    } finally {
      setBusy(false);
    }
  }
  if (!editing) {
    return (
      <div className="group flex items-start gap-2">
        <div
          className={`min-w-0 flex-1 whitespace-pre-wrap break-words ${value ? "" : "text-muted"}`}
        >
          {value || placeholder}
        </div>
        {canEdit && (
          <button
            type="button"
            aria-label={t("Editar")}
            title={t("Editar")}
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
            onClick={() => setEditing(true)}
          >
            <Icon name="edit" size={16} />
          </button>
        )}
      </div>
    );
  }
  const common = {
    autoFocus: true,
    value: draft,
    maxLength: max,
    disabled: busy,
    className:
      "w-full rounded-lg border border-accent bg-surface-2 px-2 py-1.5 text-sm outline-none",
    onChange: (e: { target: { value: string } }) => setDraft(e.target.value),
    onKeyDown: (e: React.KeyboardEvent) => {
      if (e.key === "Escape") {
        setDraft(value);
        setEditing(false);
      } else if (e.key === "Enter" && !(multiline && e.shiftKey)) {
        e.preventDefault();
        void save();
      }
    },
  };
  return (
    <div className="flex flex-col gap-1.5">
      {multiline ? <textarea rows={4} {...common} /> : <input {...common} />}
      <div className="flex items-center justify-between text-xs text-muted">
        <span>
          {draft.length}/{max}
        </span>
        <div className="flex gap-2">
          <button
            type="button"
            className="rounded-lg px-2.5 py-1 hover:bg-surface-2"
            disabled={busy}
            onClick={() => {
              setDraft(value);
              setEditing(false);
            }}
          >
            {t("Cancelar")}
          </button>
          <button
            type="button"
            className="rounded-lg bg-accent px-2.5 py-1 font-medium text-on-accent disabled:opacity-50"
            disabled={busy}
            onClick={() => void save()}
          >
            {t("Salvar")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Pedidos de entrada pendentes (F07): aprovar ou recusar. Só aparece para admins com a aprovação ligada. */
function Requests({ jid, busy, act }: { jid: string; busy: boolean; act: (a: GroupAction) => Promise<RefusedMember[]> }) {
  const [list, setList] = useState<RequestView[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = () =>
    void commands
      .groupRequests(jid)
      .then((r) => setList(r as RequestView[]))
      .catch((e: unknown) => setError(errorText(e)));
  useEffect(load, [jid]);
  if (error) return <p className="m-0 px-5 text-xs text-danger">{error}</p>;
  if (!list) return null;
  return (
    <div className="border-t-8 border-surface-2 py-3">
      <div className="px-5 pb-1 text-xs font-medium text-muted">{t("Pedidos para entrar ·")} {list.length}</div>
      {list.length === 0 && <p className="m-0 px-5 py-1 text-sm text-muted">{t("Nenhum pedido pendente.")}</p>}
      <ul className="m-0 list-none p-0">
        {list.map((r) => (
          <li key={r.jid} className="flex items-center gap-3 px-5 py-2">
            <Avatar id={r.jid} name={r.name} size={36} />
            <span className="min-w-0 flex-1 truncate text-sm">{r.name}</span>
            <button type="button" disabled={busy} className="rounded-lg px-2 py-1 text-xs text-danger hover:bg-surface-2" onClick={() => void act({ kind: "reject", member: r.jid }).then(load, () => {})}>
              {t("Recusar")}
            </button>
            <button type="button" disabled={busy} className="rounded-lg bg-accent px-2 py-1 text-xs font-medium text-on-accent" onClick={() => void act({ kind: "approve", member: r.jid }).then(load, () => {})}>
              {t("Aprovar")}
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}

export function GroupPanel({
  jid,
  group,
  title,
  onClose,
  onOpenChat,
}: {
  jid: string;
  group: GroupView | null;
  title: string;
  onClose: () => void;
  onOpenChat: (jid: string) => void;
}) {
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [query, setQuery] = useState("");
  const [menuFor, setMenuFor] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<Confirm>(null);
  const [adding, setAdding] = useState(false);
  const [link, setLink] = useState<string | null>(null);

  useEffect(() => {
    const esc = (e: KeyboardEvent) =>
      e.key === "Escape" && !confirm && !adding && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [confirm, adding, onClose]);

  const members = useMemo(
    () => filterMembers(group?.members ?? [], query),
    [group, query],
  );

  async function act(action: GroupAction): Promise<RefusedMember[]> {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const refused = await commands.groupAction(jid, action);
      if (refused.length > 0) {
        const name = (j: string) =>
          group?.members.find((m) => m.jid === j)?.name ??
          `+${j.split("@")[0]}`;
        setNotice(refused.map((r) => `${name(r.jid)}: ${r.reason}`).join("\n"));
      }
      return refused;
    } catch (e) {
      setError(errorText(e));
      throw e;
    } finally {
      setBusy(false);
    }
  }

  async function inviteLink(reset: boolean) {
    setBusy(true);
    setError(null);
    try {
      setLink(await commands.groupInviteLink(jid, reset));
      if (reset)
        setNotice(
          t("Link anterior revogado: quem tiver o antigo não consegue mais entrar."),
        );
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  const member = (m: MemberView) => {
    const role = roleLabel(m);
    const canManage = group?.i_am_admin && !m.me;
    return (
      <li key={m.jid} className="relative">
        <button
          type="button"
          className="flex w-full items-center gap-3 px-5 py-2 text-left hover:bg-surface-2"
          onClick={() => !m.me && setMenuFor(menuFor === m.jid ? null : m.jid)}
          aria-haspopup={!m.me}
        >
          <Avatar id={m.jid} name={m.name} size={40} />
          <div className="min-w-0 flex-1">
            <div className="truncate text-[15px]">{m.name}</div>
            {m.phone && m.phone !== m.name && (
              <div className="truncate text-xs text-muted">{m.phone}</div>
            )}
          </div>
          {role && (
            <span className="shrink-0 rounded-md bg-accent-soft px-1.5 py-0.5 text-[11px] font-medium text-accent">
              {role}
            </span>
          )}
        </button>
        {menuFor === m.jid && (
          <div
            role="menu"
            className="absolute right-4 top-11 z-20 w-56 rounded-xl border border-border bg-surface p-1 text-sm shadow-xl"
          >
            <button
              type="button"
              role="menuitem"
              className="flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left hover:bg-surface-2"
              onClick={() => {
                setMenuFor(null);
                onOpenChat(m.jid);
              }}
            >
              <Icon name="chats" size={16} /> {t("Conversar com")} {m.name}
            </button>
            {canManage && m.role === "member" && (
              <button
                type="button"
                role="menuitem"
                disabled={busy}
                className="flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left hover:bg-surface-2"
                onClick={() => {
                  setMenuFor(null);
                  void act({ kind: "promote", member: m.jid }).catch(() => {});
                }}
              >
                <Icon name="star" size={16} /> {t("Promover a admin do grupo")}
              </button>
            )}
            {canManage && m.role === "admin" && (
              <button
                type="button"
                role="menuitem"
                disabled={busy}
                className="flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left hover:bg-surface-2"
                onClick={() => {
                  setMenuFor(null);
                  void act({ kind: "demote", member: m.jid }).catch(() => {});
                }}
              >
                <Icon name="ban" size={16} /> {t("Remover como admin")}
              </button>
            )}
            {canManage && m.role !== "super_admin" && (
              <button
                type="button"
                role="menuitem"
                disabled={busy}
                className="flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left text-danger hover:bg-surface-2"
                onClick={() => {
                  setMenuFor(null);
                  setConfirm({
                    title: t("Remover {0}?", { 0: m.name }),
                    text: t("A pessoa sai do grupo e não recebe mais as mensagens."),
                    label: t("Remover"),
                    run: () =>
                      void act({ kind: "remove", member: m.jid }).catch(
                        () => {},
                      ),
                  });
                }}
              >
                <Icon name="trash" size={16} /> {t("Remover do grupo")}
              </button>
            )}
          </div>
        )}
      </li>
    );
  };

  const section = "border-t-8 border-surface-2 py-3";

  return (
    <aside
      aria-label={t("Dados do grupo")}
      className="anim-panel flex h-full w-[380px] shrink-0 flex-col border-l border-border bg-surface"
    >
      <header className="flex h-16 shrink-0 items-center gap-3 border-b border-border px-4">
        <button
          type="button"
          aria-label={t("Fechar")}
          className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2"
          onClick={onClose}
        >
          <Icon name="close" size={18} />
        </button>
        <h2 className="m-0 text-base font-semibold">{t("Dados do grupo")}</h2>
      </header>
      <div
        className="flex-1 overflow-y-auto"
        onClick={() => menuFor && setMenuFor(null)}
      >
        {!group ? (
          <p className="px-6 py-10 text-center text-sm text-muted">
            {t("Os dados do grupo aparecem quando houver conexão.")}
          </p>
        ) : (
          <>
            <div className="flex flex-col items-center gap-2 px-6 pb-4 pt-6 text-center">
              <GroupPhoto jid={jid} title={title} canEdit={group.can_edit_info} />
              <div className="w-full text-xl font-medium">
                <Editable
                  value={group.subject ?? title}
                  placeholder={t("Nome do grupo")}
                  max={100}
                  canEdit={group.can_edit_info}
                  onSave={async (v) =>
                    void (await act({ kind: "set_subject", subject: v }))
                  }
                />
              </div>
              <p className="m-0 text-sm text-muted">
                {t("Grupo ·")} {plural(group.members.length, "{n} participante", "{n} participantes")}
              </p>
            </div>

            <div className={`${section} px-5 text-sm`}>
              <div className="mb-1 text-xs font-medium text-muted">
                {t("Descrição")}
              </div>
              <Editable
                value={group.description ?? ""}
                placeholder={
                  group.can_edit_info
                    ? t("Adicione uma descrição ao grupo")
                    : t("Sem descrição")
                }
                max={2048}
                multiline
                canEdit={group.can_edit_info}
                onSave={async (v) =>
                  void (await act({
                    kind: "set_description",
                    description: v.trim() || null,
                  }))
                }
              />
              {group.created_ms != null && (
                <p className="m-0 mt-2 text-xs text-muted">
                  {t("Criado")}{" "}
                  {group.creator_name ? t("por {0} ", { 0: group.creator_name }) : ""}{t("em")}{" "}
                  {formatDayLabel(group.created_ms).toLowerCase()}
                </p>
              )}
            </div>

            <EveryoneMentions jid={jid} />
            <div className="border-t-8 border-surface-2 py-3">
              <DndException jid={jid} className="px-5" />
            </div>

            {group.i_am_admin && (
              <div className={section}>
                <div className="px-5 pb-1 text-xs font-medium text-muted">
                  {t("Configurações do grupo (só administradores)")}
                </div>
                <Toggle
                  label={t("Só administradores editam os dados")}
                  hint={t("Nome, foto e descrição do grupo")}
                  on={group.locked}
                  disabled={busy}
                  onChange={(on) =>
                    void act({ kind: "set_locked", on }).catch(() => {})
                  }
                />
                <Toggle
                  label={t("Só administradores enviam mensagens")}
                  hint={t("Os demais só leem")}
                  on={group.announce}
                  disabled={busy}
                  onChange={(on) =>
                    void act({ kind: "set_announce", on }).catch(() => {})
                  }
                />
                <Toggle
                  label={t("Aprovar novos participantes")}
                  hint={t("Quem entrar pelo link precisa da aprovação de um admin")}
                  on={group.approval}
                  disabled={busy}
                  onChange={(on) =>
                    void act({ kind: "set_approval", on }).catch(() => {})
                  }
                />
              </div>
            )}

            {group.my_role != null && (
              <div className={`${section} px-5`}>
                <ChatTimerSetting chat={jid} canEdit={group.i_am_admin || !group.locked} />
              </div>
            )}

            <div className={`${section} px-5`}>
              <div className="mb-2 text-xs font-medium text-muted">{t("Mídia, links e documentos")}</div>
              <Gallery chat={jid} />
            </div>

            {group.i_am_admin && group.approval && <Requests jid={jid} busy={busy} act={act} />}

            {group.i_am_admin && (
              <div className={`${section} px-5 text-sm`}>
                <div className="mb-2 text-xs font-medium text-muted">
                  {t("Convidar por link")}
                </div>
                {link ? (
                  <div className="flex flex-col gap-2">
                    <code className="block break-all rounded-lg bg-surface-2 px-3 py-2 text-xs">
                      {link}
                    </code>
                    <div className="flex gap-2">
                      <button
                        type="button"
                        className="flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 hover:bg-surface-2"
                        onClick={() =>
                          void navigator.clipboard
                            .writeText(link)
                            .then(() => setNotice("Link copiado."))
                        }
                      >
                        <Icon name="copy" size={16} /> {t("Copiar link")}
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        className="flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-danger hover:bg-surface-2"
                        onClick={() =>
                          setConfirm({
                            title: t("Revogar link?"),
                            text: t("O link atual deixa de funcionar e um novo é gerado."),
                            label: t("Revogar"),
                            run: () => void inviteLink(true),
                          })
                        }
                      >
                        <Icon name="refresh" size={16} /> {t("Revogar link")}
                      </button>
                    </div>
                  </div>
                ) : (
                  <button
                    type="button"
                    disabled={busy}
                    className="flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-accent hover:bg-surface-2"
                    onClick={() => void inviteLink(false)}
                  >
                    <Icon name="attach" size={16} /> {t("Mostrar link de convite")}
                  </button>
                )}
              </div>
            )}

            <div className={section}>
              <div className="flex items-center justify-between px-5 pb-2">
                <span className="text-xs font-medium text-muted">
                  {plural(group.members.length, "{n} participante", "{n} participantes")}
                </span>
                <button
                  type="button"
                  className="flex items-center gap-1 rounded-lg px-2 py-1 text-xs text-accent hover:bg-surface-2"
                  title={t("Salva nome, telefone e papel de cada participante num arquivo CSV que abre no Excel")}
                  onClick={() => {
                    const csv = membersCsv(group.members, {
                      name: t("Nome"),
                      phone: t("Telefone"),
                      role: t("Papel"),
                      admin: t("Admin"),
                      creator: t("Criador do grupo"),
                      member: t("Participante"),
                      you: t("você"),
                    });
                    void commands
                      .saveTextDownload(`${t("Participantes")} - ${group.subject || t("grupo")}.csv`, csv)
                      .catch((e: unknown) => setError(errorText(e)));
                  }}
                >
                  <Icon name="download" size={14} />
                  {t("Exportar para planilha")}
                </button>
              </div>
              {group.members.length > 8 && (
                <label className="mx-5 mb-2 flex items-center gap-2 rounded-xl bg-surface-2 px-3 py-1.5 text-muted">
                  <Icon name="search" size={16} />
                  <input
                    type="search"
                    placeholder={t("Pesquisar participantes")}
                    className="w-full bg-transparent text-sm text-text outline-none placeholder:text-muted"
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                  />
                </label>
              )}
              {group.can_add && (
                <button
                  type="button"
                  className="flex w-full items-center gap-3 px-5 py-2 text-left text-[15px] hover:bg-surface-2"
                  onClick={() => setAdding(true)}
                >
                  <span className="flex h-10 w-10 items-center justify-center rounded-full bg-accent text-on-accent">
                    <Icon name="plus" size={20} />
                  </span>
                  {t("Adicionar participantes")}
                </button>
              )}
              <ul className="m-0 list-none p-0">{members.map(member)}</ul>
            </div>

            {group.my_role != null && <MemberLabelSetting jid={jid} />}
            {group.my_role != null && (
              <div className={section}>
                <button
                  type="button"
                  className="flex w-full items-center gap-3 px-5 py-2.5 text-left text-danger hover:bg-surface-2"
                  onClick={() =>
                    setConfirm({
                      title: t("Sair do grupo?"),
                      text: t("Você deixa de receber as mensagens. A conversa continua na lista até você apagá-la."),
                      label: t("Sair"),
                      run: () => void later(t("Saindo do grupo"), () => act({ kind: "leave" })),
                    })
                  }
                >
                  <Icon name="logout" size={18} /> {t("Sair do grupo")}
                </button>
                <button
                  type="button"
                  className="flex w-full items-center gap-3 px-5 py-2.5 text-left text-danger hover:bg-surface-2"
                  onClick={() =>
                    setConfirm({
                      title: t("Denunciar o grupo?"),
                      text: t("As últimas mensagens do grupo vão para análise do WhatsApp. Ninguém do grupo é avisado."),
                      label: t("Denunciar"),
                      run: () =>
                        void commands
                          .report(jid, null, "group", false)
                          .then(() => setNotice(t("Denúncia enviada.")))
                          .catch((e: unknown) => setError(errorText(e))),
                    })
                  }
                >
                  <Icon name="alert" size={18} /> {t("Denunciar grupo")}
                </button>
              </div>
            )}
          </>
        )}
      </div>
      {(error || notice) && (
        <div
          className="shrink-0 border-t border-border px-5 py-2 text-xs"
          role={error ? "alert" : "status"}
        >
          {error && <p className="m-0 text-danger">{error}</p>}
          {notice && (
            <p className="m-0 whitespace-pre-line text-muted">{notice}</p>
          )}
        </div>
      )}
      {confirm && (
        <div
          role="dialog"
          aria-label={confirm.title}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6"
        >
          <div className="flex w-full max-w-sm flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl">
            <p className="m-0 text-base font-medium">{confirm.title}</p>
            <p className="m-0 text-muted">{confirm.text}</p>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                className="rounded-lg px-3 py-1.5 hover:bg-surface-2"
                onClick={() => setConfirm(null)}
              >
                {t("Cancelar")}
              </button>
              <button
                type="button"
                className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white disabled:opacity-50"
                disabled={busy}
                onClick={() => {
                  const c = confirm;
                  setConfirm(null);
                  c.run();
                }}
              >
                {confirm.label}
              </button>
            </div>
          </div>
        </div>
      )}
      {adding && group && (
        <AddMembersDialog
          existing={group.members.map((m) => m.jid)}
          onClose={() => setAdding(false)}
          onAdd={async (jids) => {
            const refused = await act({ kind: "add", members: jids });
            const ok = jids.length - refused.length;
            if (ok > 0 && refused.length === 0)
              setNotice(
                plural(ok, "Participante adicionado.", "{n} participantes adicionados."),
              );
            setAdding(false);
          }}
        />
      )}
    </aside>
  );
}

/** Minha etiqueta no grupo (F11): aparece ao lado do meu nome para todos. */
function MemberLabelSetting({ jid }: { jid: string }) {
  const [label, setLabel] = useState<string | null>(null);
  const [saved, setSaved] = useState("");
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void commands
      .myMemberLabel(jid)
      .then((l) => {
        setLabel(l);
        setSaved(l);
      })
      .catch(() => setLabel(""));
  }, [jid]);
  if (label == null) return null;
  return (
    <form
      className="flex flex-col gap-1 border-t border-border px-5 py-3 text-sm"
      onSubmit={(e) => {
        e.preventDefault();
        setError(null);
        void commands
          .setMemberLabel(jid, label)
          .then(() => setSaved(label.trim()))
          .catch((err: unknown) => setError(errorText(err)));
      }}
    >
      <label className="text-xs font-semibold uppercase tracking-wide text-muted" htmlFor="ponte-member-label">
        {t("Sua etiqueta neste grupo")}
      </label>
      <div className="flex gap-2">
        <input
          id="ponte-member-label"
          maxLength={30}
          placeholder={t("Ex.: Tesoureira")}
          className="min-w-0 flex-1 rounded-lg border border-border bg-surface-2 px-3 py-1.5 outline-none focus:border-accent"
          value={label}
          onChange={(e) => setLabel(e.target.value)}
        />
        <button type="submit" disabled={label.trim() === saved} className="rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50">
          {t("Salvar")}
        </button>
      </div>
      <p className="m-0 text-xs text-muted">{t("Aparece ao lado do seu nome para todos do grupo.")}</p>
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </form>
  );
}

/** Foto do grupo (F05): quem pode editar os dados troca ou tira; recorte quadrado como o da foto de perfil. */
export function GroupPhoto({ jid, title, canEdit, size = 120 }: { jid: string; title: string; canEdit: boolean; size?: number }) {
  const file = useRef<HTMLInputElement>(null);
  const [photoKey, setPhotoKey] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const run = (p: Promise<unknown>) => {
    setBusy(true);
    setError(null);
    void p
      .then(() => setPhotoKey((k) => k + 1))
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="flex flex-col items-center gap-1">
      <Avatar key={photoKey} id={jid} name={title} size={size} group />
      {canEdit && (
        <div className="flex gap-1">
          <button type="button" disabled={busy} className="rounded-lg px-2 py-1 text-xs text-accent hover:bg-surface-2 disabled:opacity-50" onClick={() => file.current?.click()}>
            {t("Trocar foto")}
          </button>
          <button type="button" disabled={busy} className="rounded-lg px-2 py-1 text-xs text-danger hover:bg-surface-2 disabled:opacity-50" onClick={() => run(commands.setGroupPhoto(jid, null))}>
            {t("Remover foto")}
          </button>
        </div>
      )}
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
      <input
        ref={file}
        type="file"
        accept="image/jpeg,image/png,image/webp"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = "";
          if (f) run(squareJpeg(f).then((jpg) => commands.setGroupPhoto(jid, Array.from(jpg))));
        }}
      />
    </div>
  );
}

/** Menção a todos ("@todos") num grupo silenciado: avisa por padrão, como uma menção a você; dá para desligar aqui. */
function EveryoneMentions({ jid }: { jid: string }) {
  const [p, save] = usePreferences();
  const quiet = p.quiet_everyone.includes(jid);
  return (
    <div className="border-t-8 border-surface-2 py-3">
      <Toggle
        label={t("Avisar menções a todos (@todos)")}
        hint={t("Mesmo com o grupo silenciado, como uma menção a você.")}
        on={!quiet}
        disabled={false}
        onChange={(on) =>
          void save({
            ...p,
            quiet_everyone: on ? p.quiet_everyone.filter((j) => j !== jid) : [...p.quiet_everyone, jid],
          }).catch(() => {})
        }
      />
    </div>
  );
}
