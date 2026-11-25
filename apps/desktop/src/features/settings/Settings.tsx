// Configurações: aparência (paleta e tema) e conta (conexão, banco local, desconectar).
import { useState } from "react";
import { commands, type AppStatus, type Appearance } from "../../lib/ipc/bindings";
import { connectionLabel } from "../../lib/status";
import { PALETTES } from "../../lib/theme";
import { Icon, type IconName } from "../../ui/Icon";

const toneClass = { ok: "bg-ok", warn: "bg-warn", danger: "bg-danger", muted: "bg-muted" } as const;

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="flex flex-col gap-3">
      <h2 className="m-0 text-xs font-semibold uppercase tracking-wide text-muted">{title}</h2>
      {children}
    </section>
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
      setError(String(e));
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
        Desconectar este computador
      </button>
    );
  }
  return (
    <div className="flex flex-col gap-3 rounded-xl border border-danger/40 bg-surface-2 p-3 text-sm">
      <p className="m-0">
        Este computador sai dos dispositivos conectados da sua conta, e a chave e o banco locais são apagados. Para
        usar de novo, será preciso vincular outra vez.
      </p>
      <div className="flex gap-2">
        <button
          type="button"
          className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white disabled:opacity-60"
          onClick={() => void doLogout()}
          disabled={busy}
        >
          {busy ? "Desconectando…" : "Desconectar"}
        </button>
        <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface" onClick={() => setConfirming(false)} disabled={busy}>
          Cancelar
        </button>
      </div>
      {error && <p className="m-0 text-danger">{error}</p>}
    </div>
  );
}

const THEMES: { id: Appearance["theme"]; label: string; icon: IconName }[] = [
  { id: "system", label: "Sistema", icon: "monitor" },
  { id: "light", label: "Claro", icon: "sun" },
  { id: "dark", label: "Escuro", icon: "moon" },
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
  const set = (a: Appearance) => onAppearance(a).catch((e: unknown) => setError(String(e)));
  return (
    <div className="flex h-full flex-col">
      <header className="px-5 pb-3 pt-5">
        <h1 className="m-0 text-xl font-semibold">Configurações</h1>
      </header>
      <div className="flex min-h-0 flex-1 flex-col gap-7 overflow-y-auto px-5 pb-6">
        <Section title="Aparência">
          <AppearancePicker value={appearance} onChange={(a) => void set(a)} />
          {error && <p className="m-0 text-sm text-danger">{error}</p>}
        </Section>

        <Section title="Conta">
          <dl className="m-0 flex flex-col divide-y divide-border rounded-xl bg-surface-2 text-sm">
            <div className="flex items-center justify-between gap-4 px-3 py-2.5">
              <dt className="text-muted">Conexão</dt>
              <dd className="m-0 inline-flex items-center gap-2">
                <span className={`h-2 w-2 rounded-full ${toneClass[label.tone]}`} aria-hidden />
                {label.text}
              </dd>
            </div>
            <div className="flex items-center justify-between gap-4 px-3 py-2.5">
              <dt className="text-muted">Banco local</dt>
              <dd className="m-0 inline-flex items-center gap-1.5">
                <Icon name="lock" size={15} />
                Cifrado (SQLCipher {status.db_cipher_version})
              </dd>
            </div>
            <div className="flex items-center justify-between gap-4 px-3 py-2.5">
              <dt className="text-muted">Nome no celular</dt>
              <dd className="m-0">{status.device_name}</dd>
            </div>
            <div className="flex items-center justify-between gap-4 px-3 py-2.5">
              <dt className="text-muted">Versão</dt>
              <dd className="m-0">{status.version}</dd>
            </div>
          </dl>
          <LogoutButton />
        </Section>

        <p className="m-0 text-xs leading-relaxed text-muted">
          O Ponte Messenger é um cliente independente. Não é um produto oficial do WhatsApp nem da Meta.
        </p>
      </div>
    </div>
  );
}

/** Escolha de paleta e tema (Configurações e boas-vindas). */
export function AppearancePicker({ value, onChange }: { value: Appearance; onChange: (a: Appearance) => void }) {
  return (
    <div className="flex flex-col gap-3">
            <div className="grid grid-cols-3 gap-2" role="radiogroup" aria-label="Paleta">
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
            <div className="flex rounded-xl bg-surface-2 p-1" role="radiogroup" aria-label="Tema">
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
