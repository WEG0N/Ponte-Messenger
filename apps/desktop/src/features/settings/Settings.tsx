// Configurações: aparência (paleta e tema) e conta (conexão, banco local, desconectar).
import { useEffect, useState } from "react";
import { commands, events, type AppStatus, type Appearance, type CallDevices, type DevicePrefs, type TranscriptionState } from "../../lib/ipc/bindings";
import { formatSize } from "../../lib/format";
import { connectionLabel } from "../../lib/status";
import { PALETTES } from "../../lib/theme";
import { Icon, type IconName } from "../../ui/Icon";
import { PrivacySettings } from "./PrivacySettings";
import { LockSettings } from "./LockSettings";
import { AboutSettings } from "./AboutSettings";
import { StorageSettings } from "./StorageSettings";
import { ProfileSettings } from "./ProfileSettings";
import { ChatSettings, LanguageSetting, NotificationSettings, StartupSettings, ZoomSetting } from "./PreferenceSettings";
import { errorText, t } from "../../lib/i18n";

const toneClass = { ok: "bg-ok", warn: "bg-warn", danger: "bg-danger", muted: "bg-muted" } as const;

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="flex flex-col gap-3">
      <h2 className="m-0 text-xs font-semibold uppercase tracking-wide text-muted">{title}</h2>
      {children}
    </section>
  );
}

/** Transcrição de mensagens de voz (D08): desligada até o usuário ativar, que baixa o modelo. */
function TranscriptionSettings() {
  const [st, setSt] = useState<TranscriptionState | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void commands.transcriptionState().then(setSt).catch(() => {});
    const un = events.transcriptionStateEvent.listen((e) => setSt(e.payload));
    return () => {
      void un.then((f) => f());
    };
  }, []);
  if (!st) return null;
  const run = (p: Promise<unknown>) => void p.catch((e: unknown) => setError(errorText(e))).then(() => commands.transcriptionState().then(setSt));
  return (
    <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
      <div className="flex items-center justify-between gap-3">
        <div>
          <div className="font-medium">{t("Transcrever mensagens de voz")}</div>
          <div className="text-xs text-muted">{t("Roda neste computador: o áudio não é enviado para lugar nenhum.")}</div>
        </div>
        {st.installed ? (
          <button type="button" className="shrink-0 rounded-lg px-3 py-1.5 text-danger hover:bg-surface" onClick={() => run(commands.disableTranscription())}>
            {t("Desativar")}
          </button>
        ) : (
          <button
            type="button"
            disabled={!st.supported || st.downloading}
            className="shrink-0 rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50"
            onClick={() => run(commands.enableTranscription())}
          >
            {st.downloading ? `${Math.round((st.progress ?? 0) * 100)}%` : t("Ativar")}
          </button>
        )}
      </div>
      {!st.installed && st.supported && !st.downloading && (
        <p className="m-0 text-xs text-muted">{t("Ativar baixa o modelo de reconhecimento de fala (")}{formatSize(st.size)}{t(") uma vez.")}</p>
      )}
      {st.downloading && (
        <div className="flex items-center gap-2">
          <span className="h-1.5 flex-1 overflow-hidden rounded-full bg-surface">
            <span className="block h-full bg-accent" style={{ width: `${(st.progress ?? 0) * 100}%` }} />
          </span>
          <button type="button" className="text-xs text-muted hover:text-text" onClick={() => run(commands.disableTranscription())}>
            {t("Cancelar")}
          </button>
        </div>
      )}
      {!st.supported && <p className="m-0 text-xs text-muted">{t("Este processador não tem as instruções (AVX2) necessárias para transcrever.")}</p>}
      {(error ?? st.error) && <p className="m-0 text-xs text-danger">{error ?? st.error}</p>}
      {st.installed && <p className="m-0 text-xs text-muted">{t("Pronto: use \"Transcrever\" nas mensagens de voz.")}</p>}
    </div>
  );
}

/** Dispositivos das chamadas (J05): valem a partir da próxima chamada. */
function DeviceSettings() {
  const [d, setD] = useState<CallDevices | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = () => void commands.callDevices().then(setD).catch((e: unknown) => setError(errorText(e)));
  useEffect(load, []);
  if (!d) return error ? <p className="m-0 text-xs text-danger">{error}</p> : null;
  const save = (prefs: DevicePrefs) => {
    setD({ ...d, chosen: prefs });
    void commands.setCallDevices(prefs).catch((e: unknown) => setError(errorText(e)));
  };
  const rows: { key: keyof DevicePrefs; label: string; list: CallDevices["mics"]; none: string }[] = [
    { key: "mic", label: t("Microfone"), list: d.mics, none: t("Nenhum microfone encontrado") },
    { key: "speaker", label: t("Alto-falante"), list: d.speakers, none: t("Nenhum alto-falante encontrado") },
    { key: "camera", label: t("Câmera"), list: d.cameras, none: t("Nenhuma câmera encontrada") },
  ];
  return (
    <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
      {rows.map((r) => {
        const value = d.chosen[r.key] ?? "";
        const missing = value !== "" && !r.list.some((o) => o.id === value);
        return (
          <label key={r.key} className="flex items-center justify-between gap-3">
            <span className="shrink-0 font-medium">{r.label}</span>
            <select
              className="min-w-0 max-w-[60%] flex-1 truncate rounded-lg bg-surface px-2 py-1.5 text-text"
              value={value}
              disabled={r.list.length === 0}
              onChange={(e) => save({ ...d.chosen, [r.key]: e.target.value || null })}
            >
              <option value="">{r.list.length === 0 ? r.none : r.key === "camera" ? t("Primeira disponível") : t("Padrão do Windows")}</option>
              {missing && <option value={value}>{t("Desconectado (usa o padrão)")}</option>}
              {r.list.map((o) => (
                <option key={o.id} value={o.id}>
                  {o.name}
                </option>
              ))}
            </select>
          </label>
        );
      })}
      <div className="flex items-center justify-between gap-2">
        <p className="m-0 text-xs text-muted">{t("Vale a partir da próxima chamada.")}</p>
        <button type="button" className="text-xs text-muted hover:text-text" onClick={load}>
          {t("Atualizar lista")}
        </button>
      </div>
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}

function LogoutButton() {
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function doLogout() {
    setBusy(true);
    setError(null);
    try {
      await commands.logout();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }
  if (!confirming) {
    return (
      <button
        type="button"
        className="flex items-center gap-2 rounded-xl px-3 py-2.5 text-left text-sm text-danger hover:bg-surface-2"
        onClick={() => setConfirming(true)}
      >
        <Icon name="logout" size={18} />
        {t("Desconectar este computador")}
      </button>
    );
  }
  return (
    <div className="flex flex-col gap-3 rounded-xl border border-danger/40 bg-surface-2 p-3 text-sm">
      <p className="m-0">
        {t("Este computador sai dos dispositivos conectados da sua conta, e a chave e o banco locais são apagados. Para usar de novo, será preciso vincular outra vez.")}
      </p>
      <div className="flex gap-2">
        <button
          type="button"
          className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white disabled:opacity-60"
          onClick={() => void doLogout()}
          disabled={busy}
        >
          {busy ? t("Desconectando…") : t("Desconectar")}
        </button>
        <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface" onClick={() => setConfirming(false)} disabled={busy}>
          {t("Cancelar")}
        </button>
      </div>
      {error && <p className="m-0 text-danger">{error}</p>}
    </div>
  );
}

const THEMES: { id: Appearance["theme"]; label: string; icon: IconName }[] = [
  { id: "system", label: t("Sistema"), icon: "monitor" },
  { id: "light", label: t("Claro"), icon: "sun" },
  { id: "dark", label: t("Escuro"), icon: "moon" },
];

export function Settings({
  status,
  appearance,
  onAppearance,
}: {
  status: AppStatus;
  appearance: Appearance;
  onAppearance: (a: Appearance) => Promise<void>;
}) {
  const [error, setError] = useState<string | null>(null);
  const label = connectionLabel(status.connection);
  const set = (a: Appearance) => onAppearance(a).catch((e: unknown) => setError(errorText(e)));
  return (
    <div className="flex h-full flex-col">
      <header className="px-5 pb-3 pt-5">
        <h1 className="m-0 text-xl font-semibold">{t("Configurações")}</h1>
      </header>
      <div className="flex min-h-0 flex-1 flex-col gap-7 overflow-y-auto px-5 pb-6">
        <Section title={t("Perfil")}>
          <ProfileSettings />
        </Section>

        <Section title={t("Aparência")}>
          <AppearancePicker value={appearance} onChange={(a) => void set(a)} />
          <ZoomSetting />
          <LanguageSetting />
          {error && <p className="m-0 text-sm text-danger">{error}</p>}
        </Section>

        <Section title={t("Notificações")}>
          <NotificationSettings />
        </Section>

        <Section title={t("Conversas")}>
          <ChatSettings />
        </Section>

        <Section title={t("Privacidade")}>
          <PrivacySettings />
        </Section>

        <Section title={t("Bloqueio do app")}>
          <LockSettings />
        </Section>

        <Section title={t("Chamadas")}>
          <DeviceSettings />
        </Section>

        <Section title={t("Mensagens de voz")}>
          <TranscriptionSettings />
        </Section>

        <Section title={t("Armazenamento")}>
          <StorageSettings />
        </Section>

        <Section title={t("Inicialização")}>
          <StartupSettings />
        </Section>

        <Section title={t("Conta")}>
          <dl className="m-0 flex flex-col divide-y divide-border rounded-xl bg-surface-2 text-sm">
            <div className="flex items-center justify-between gap-4 px-3 py-2.5">
              <dt className="text-muted">{t("Conexão")}</dt>
              <dd className="m-0 inline-flex items-center gap-2">
                <span className={`h-2 w-2 rounded-full ${toneClass[label.tone]}`} aria-hidden />
                {label.text}
              </dd>
            </div>
            <div className="flex items-center justify-between gap-4 px-3 py-2.5">
              <dt className="text-muted">{t("Banco local")}</dt>
              <dd className="m-0 inline-flex items-center gap-1.5">
                <Icon name="lock" size={15} />
                {t("Cifrado (SQLCipher")} {status.db_cipher_version})
              </dd>
            </div>
            <div className="flex items-center justify-between gap-4 px-3 py-2.5">
              <dt className="text-muted">{t("Nome no celular")}</dt>
              <dd className="m-0">{status.device_name}</dd>
            </div>
            <div className="flex items-center justify-between gap-4 px-3 py-2.5">
              <dt className="text-muted">{t("Versão")}</dt>
              <dd className="m-0">{status.version}</dd>
            </div>
          </dl>
          <LogoutButton />
        </Section>

        <Section title={t("Sobre")}>
          <AboutSettings version={status.version} />
        </Section>
      </div>
    </div>
  );
}

/** Escolha de paleta e tema (Configurações e boas-vindas). */
export function AppearancePicker({ value, onChange }: { value: Appearance; onChange: (a: Appearance) => void }) {
  return (
    <div className="flex flex-col gap-3">
            <div className="grid grid-cols-3 gap-2" role="radiogroup" aria-label={t("Paleta")}>
              {PALETTES.map((p) => {
                const on = value.palette === p.id;
                return (
                  <button
                    key={p.id}
                    type="button"
                    role="radio"
                    aria-checked={on}
                    className={`flex flex-col items-center gap-2 rounded-xl border p-2.5 text-xs ${
                      on ? "border-accent bg-accent-soft font-semibold" : "border-border hover:bg-surface-2"
                    }`}
                    onClick={() => onChange({ ...value, palette: p.id })}
                  >
                    <span className="flex h-10 w-full overflow-hidden rounded-lg" aria-hidden>
                      {p.swatch.map((c) => (
                        <span key={c} className="flex-1" style={{ background: c }} />
                      ))}
                    </span>
                    {p.label}
                  </button>
                );
              })}
            </div>
            <div className="flex rounded-xl bg-surface-2 p-1" role="radiogroup" aria-label={t("Tema")}>
              {THEMES.map((t) => {
                const on = value.theme === t.id;
                return (
                  <button
                    key={t.id}
                    type="button"
                    role="radio"
                    aria-checked={on}
                    className={`flex flex-1 items-center justify-center gap-1.5 rounded-lg py-1.5 text-sm ${
                      on ? "bg-surface font-medium shadow-sm" : "text-muted hover:text-text"
                    }`}
                    onClick={() => onChange({ ...value, theme: t.id })}
                  >
                    <Icon name={t.icon} size={16} />
                    {t.label}
                  </button>
                );
              })}
            </div>
    </div>
  );
}
