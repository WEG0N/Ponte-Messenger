// Escolha de paleta e tema: nas Configurações e na tela de boas-vindas (fica fora do pacote das Configurações,
// que só carrega quando abertas).
import type { Appearance } from "../../lib/ipc/bindings";
import { PALETTES } from "../../lib/theme";
import { t } from "../../lib/i18n";
import { Icon, type IconName } from "../../ui/Icon";

const THEMES: { id: Appearance["theme"]; label: string; icon: IconName }[] = [
  { id: "system", label: t("Sistema"), icon: "monitor" },
  { id: "light", label: t("Claro"), icon: "sun" },
  { id: "dark", label: t("Escuro"), icon: "moon" },
];

/** Escolha de paleta e tema (Configurações e boas-vindas). */
export function AppearancePicker({ value, onChange }: { value: Appearance; onChange: (a: Appearance) => void }) {
  return (
    <div className="flex flex-col gap-3">
            <div className="grid grid-cols-4 gap-2" role="radiogroup" aria-label={t("Paleta")}>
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
