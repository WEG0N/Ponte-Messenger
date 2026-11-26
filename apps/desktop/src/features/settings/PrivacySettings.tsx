// Privacidade (K01–K08, K10, J14): quem vê o quê e quem pode me ligar, a confirmação de leitura, o temporizador
// padrão, as prévias de link e os contatos bloqueados. Os valores vêm do servidor ao abrir (precisa de conexão).
import { useEffect, useState } from "react";
import { commands, events, type BlockedView, type PrivacyChoice, type PrivacyView } from "../../lib/ipc/bindings";
import { CHOICE_LABEL, PRIVACY_LABEL, TIMER_OPTIONS } from "../../lib/privacy";
import { Avatar } from "../chats/Avatar";
import { AddMembersDialog } from "../groups/AddMembersDialog";
import { errorText, t } from "../../lib/i18n";

export function PrivacySettings() {
  const [view, setView] = useState<PrivacyView | null>(null);
  const [blocked, setBlocked] = useState<BlockedView[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [adding, setAdding] = useState(false);

  const load = () => {
    void commands.privacyState().then(setView).catch((e: unknown) => setError(errorText(e)));
    void commands.listBlocked().then(setBlocked).catch((e: unknown) => setError(errorText(e)));
  };
  useEffect(() => {
    load();
    const un = events.accountSettingsEvent.listen(() => void commands.privacyState().then(setView).catch(() => {}));
    return () => {
      void un.then((f) => f());
    };
  }, []);

  const run = async (p: Promise<unknown>, after?: () => void) => {
    setBusy(true);
    setError(null);
    try {
      await p;
      after?.();
    } catch (e) {
      setError(errorText(e));
      load();
    } finally {
      setBusy(false);
    }
  };

  if (!view) {
    return (
      <div className="rounded-xl bg-surface-2 p-3 text-sm text-muted">
        {error ? <span className="text-danger">{error}</span> : t("Carregando a privacidade…")}
        {error && (
          <button type="button" className="ml-2 text-xs text-text underline" onClick={load}>
            {t("Tentar de novo")}
          </button>
        )}
      </div>
    );
  }

  const select = "min-w-0 max-w-[55%] rounded-lg bg-surface px-2 py-1.5 text-text disabled:opacity-50";
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
        {view.entries.map((e) => {
          const options: PrivacyChoice[] = e.choices.includes(e.value) ? e.choices : [e.value, ...e.choices];
          return (
            <label key={e.key} className="flex items-center justify-between gap-3">
              <span className="font-medium">{PRIVACY_LABEL[e.key]}</span>
              <select
                className={select}
                value={e.value}
                disabled={busy}
                onChange={(ev) => {
                  const value = ev.target.value as PrivacyChoice;
                  setView({ ...view, entries: view.entries.map((x) => (x.key === e.key ? { ...x, value } : x)) });
                  void run(commands.setPrivacy(e.key, value));
                }}
              >
                {options.map((c) => (
                  <option key={c} value={c} disabled={!e.choices.includes(c)}>
                    {CHOICE_LABEL[c]}
                  </option>
                ))}
              </select>
            </label>
          );
        })}
        {view.entries.some((e) => e.value === "contacts_except") && (
          <p className="m-0 text-xs text-muted">{t("A lista de exceções de \"Meus contatos, exceto…\" é editada no celular.")}</p>
        )}
      </div>

      <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
        <label className="flex items-center justify-between gap-3">
          <span>
            <span className="block font-medium">{t("Temporizador padrão")}</span>
            <span className="text-xs text-muted">{t("Para novas conversas; as atuais não mudam.")}</span>
          </span>
          <select
            className={select}
            value={view.default_timer ?? ""}
            disabled={busy}
            onChange={(ev) => {
              const secs = Number(ev.target.value);
              void run(commands.setDefaultTimer(secs), () => setView({ ...view, default_timer: secs }));
            }}
          >
            {view.default_timer == null && <option value="">{t("Não informado")}</option>}
            {TIMER_OPTIONS.map((t) => (
              <option key={t.secs} value={t.secs}>
                {t.label}
              </option>
            ))}
          </select>
        </label>
        <label className="flex items-center justify-between gap-3">
          <span>
            <span className="block font-medium">{t("Desativar prévias de link")}</span>
            <span className="text-xs text-muted">{t("Vale para a conta toda, também no celular.")}</span>
          </span>
          <input
            type="checkbox"
            checked={view.link_previews_off}
            disabled={busy}
            onChange={(ev) => {
              const off = ev.target.checked;
              void run(commands.setLinkPreviewsOff(off), () => setView({ ...view, link_previews_off: off }));
            }}
          />
        </label>
      </div>

      <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
        <div className="flex items-center justify-between">
          <span className="font-medium">{t("Contatos bloqueados")}{blocked ? ` (${blocked.length})` : ""}</span>
          <button type="button" className="rounded-lg px-2 py-1 text-xs hover:bg-surface" onClick={() => setAdding(true)}>
            {t("Bloquear contato")}
          </button>
        </div>
        {blocked?.length === 0 && <p className="m-0 text-xs text-muted">{t("Ninguém bloqueado.")}</p>}
        {blocked?.map((b) => (
          <div key={b.jid} className="flex items-center gap-2">
            <Avatar id={b.jid} name={b.name} size={28} />
            <span className="min-w-0 flex-1 truncate">{b.name}</span>
            <button
              type="button"
              disabled={busy}
              className="rounded px-2 py-0.5 text-xs text-accent hover:bg-surface disabled:opacity-50"
              onClick={() => void run(commands.setBlocked(b.jid, false), () => setBlocked(blocked.filter((x) => x.jid !== b.jid)))}
            >
              {t("Desbloquear")}
            </button>
          </div>
        ))}
      </div>

      <p className="m-0 rounded-xl bg-surface-2 p-3 text-xs text-muted">
        {t("Verificação em duas etapas, mudar de número e apagar a conta só podem ser feitos no celular.")}
      </p>
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
      {adding && (
        <AddMembersDialog
          title={t("Bloquear contatos")}
          actionLabel={t("Bloquear")}
          existing={blocked?.map((b) => b.jid) ?? []}
          onClose={() => setAdding(false)}
          onAdd={async (jids) => {
            for (const j of jids) await commands.setBlocked(j, true);
            setAdding(false);
            load();
          }}
        />
      )}
    </div>
  );
}
