// Preferências deste computador: notificações por tipo, prévia e som (L02); Enter envia e corretor (L04); tamanho
// da interface (L03); iniciar com o Windows (L10). Valem na hora.
import { useEffect, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import type { Preferences_Serialize as Preferences } from "../../lib/ipc/bindings";
import { usePreferences, ZOOM_OPTIONS } from "../../lib/prefs";
import { ShortcutsDialog } from "../shortcuts/ShortcutsDialog";
import { errorText, langChoice, type LangChoice, setLangChoice, t } from "../../lib/i18n";

type BoolKey = { [K in keyof Preferences]: Preferences[K] extends boolean ? K : never }[keyof Preferences];

function Toggle({ label, hint, k, p, save, disabled = false }: { label: string; hint?: string; k: BoolKey; p: Preferences; save: (k: BoolKey, v: boolean) => void; disabled?: boolean }) {
  return (
    <label className={`flex items-center justify-between gap-3 ${disabled ? "opacity-50" : ""}`}>
      <span>
        <span className="block">{label}</span>
        {hint && <span className="text-xs text-muted">{hint}</span>}
      </span>
      <input type="checkbox" checked={p[k]} disabled={disabled} onChange={(e) => save(k, e.target.checked)} />
    </label>
  );
}

const card = "flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm";

/** Não perturbe (M08): por quanto tempo. */
const DND_OPTIONS: { label: string; ms: number | "tomorrow" | "always" }[] = [
  { label: t("1 hora"), ms: 3_600_000 },
  { label: t("8 horas"), ms: 8 * 3_600_000 },
  { label: t("Até amanhã às 8h"), ms: "tomorrow" },
  { label: t("Até eu desligar"), ms: "always" },
];

function dndUntil(o: (typeof DND_OPTIONS)[number]["ms"]): number {
  if (o === "always") return -1;
  if (o === "tomorrow") {
    const d = new Date();
    d.setDate(d.getDate() + 1);
    d.setHours(8, 0, 0, 0);
    return d.getTime();
  }
  return Date.now() + o;
}

export function NotificationSettings() {
  const [p, save, error, saveAll] = useSaver();
  const until = p.dnd_until_ms ?? 0;
  const dndOn = until < 0 || until > Date.now();
  return (
    <div className={card}>
      <div className="flex items-center justify-between gap-3">
        <span>
          <span className="block">{t("Não perturbe")}</span>
          <span className="text-xs text-muted">
            {!dndOn
              ? t("Sem avisos de mensagens e chamadas por um tempo. O modo Foco do Windows também silencia.")
              : until < 0
                ? t("Ligado até você desligar.")
                : t("Ligado até {0}.", { 0: new Date(until).toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit" }) })}
          </span>
        </span>
        {dndOn ? (
          <button type="button" className="shrink-0 rounded-lg px-2 py-1 text-xs text-accent hover:bg-surface" onClick={() => saveAll({ ...p, dnd_until_ms: 0 })}>
            {t("Desligar")}
          </button>
        ) : (
          <select
            aria-label={t("Não perturbe por")}
            className="shrink-0 rounded-lg border border-border bg-surface px-2 py-1 text-xs"
            value=""
            onChange={(e) => {
              const o = DND_OPTIONS[Number(e.target.value)];
              if (o) saveAll({ ...p, dnd_until_ms: dndUntil(o.ms) });
            }}
          >
            <option value="" disabled>
              {t("Ligar…")}
            </option>
            {DND_OPTIONS.map((o, i) => (
              <option key={o.label} value={i}>
                {o.label}
              </option>
            ))}
          </select>
        )}
      </div>
      <Toggle label={t("Conversas individuais")} k="notify_messages" p={p} save={save} />
      <Toggle label={t("Grupos")} hint={t("Menções a você avisam mesmo com o grupo silenciado.")} k="notify_groups" p={p} save={save} />
      <Toggle label={t("Chamadas")} hint={t("A janela da chamada aparece de qualquer jeito.")} k="notify_calls" p={p} save={save} />
      <Toggle label={t("Mostrar o texto da mensagem")} k="notify_preview" p={p} save={save} />
      <Toggle label={t("Som")} k="notify_sound" p={p} save={save} />
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}

export function ChatSettings() {
  const [p, save, error] = useSaver();
  const [keys, setKeys] = useState(false);
  return (
    <div className={card}>
      {keys && <ShortcutsDialog onClose={() => setKeys(false)} />}
      <Toggle label={t("Enter envia a mensagem")} hint={p.enter_sends ? t("Shift+Enter quebra a linha.") : t("Ctrl+Enter envia; Enter quebra a linha.")} k="enter_sends" p={p} save={save} />
      <Toggle label={t("Corretor ortográfico")} k="spellcheck" p={p} save={save} />
      <button type="button" className="self-start rounded-lg px-2 py-1 text-xs hover:bg-surface" onClick={() => setKeys(true)}>
        {t("Ver atalhos de teclado (Ctrl+/)")}
      </button>
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}

/** Idioma da interface (L07): trocar recarrega a janela. */
export function LanguageSetting() {
  const [choice, setChoice] = useState<LangChoice>(langChoice());
  return (
    <label className="flex items-center justify-between gap-3 rounded-xl bg-surface-2 p-3 text-sm">
      <span>{t("Idioma")}</span>
      <select
        className="rounded-lg bg-surface px-2 py-1.5"
        value={choice}
        onChange={(e) => {
          const c = e.target.value as LangChoice;
          setChoice(c);
          setLangChoice(c);
        }}
      >
        <option value="system">{t("Seguir o Windows")}</option>
        <option value="pt-BR">Português (Brasil)</option>
        <option value="en">English</option>
      </select>
    </label>
  );
}

export function ZoomSetting() {
  const [p, , error, saveAll] = useSaver();
  return (
    <label className="flex items-center justify-between gap-3 rounded-xl bg-surface-2 p-3 text-sm">
      <span>{t("Tamanho da interface")}</span>
      <select className="rounded-lg bg-surface px-2 py-1.5" value={p.zoom} onChange={(e) => saveAll({ ...p, zoom: Number(e.target.value) })}>
        {ZOOM_OPTIONS.map((z) => (
          <option key={z} value={z}>
            {z}%
          </option>
        ))}
      </select>
      {error && <span className="text-xs text-danger">{error}</span>}
    </label>
  );
}

/** "Enviar para" do Windows (M06): o atalho do Ponte na pasta do usuário. */
function SendToSetting() {
  const [on, setOn] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void commands
      .sendToEnabled()
      .then(setOn)
      .catch(() => setOn(false));
  }, []);
  return (
    <>
      <label className="flex items-center justify-between gap-3">
        <span>
          <span className="block">{t("Mostrar no \"Enviar para\" do Windows")}</span>
          <span className="text-xs text-muted">{t("Clique com o botão direito num arquivo → Enviar para → Ponte Messenger.")}</span>
        </span>
        <input
          type="checkbox"
          checked={on ?? false}
          disabled={on == null}
          onChange={(e) => {
            const v = e.target.checked;
            setError(null);
            void commands
              .setSendTo(v)
              .then(() => setOn(v))
              .catch((err: unknown) => setError(errorText(err)));
          }}
        />
      </label>
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </>
  );
}

export function StartupSettings() {
  const [p, save, error] = useSaver();
  return (
    <div className={card}>
      <Toggle label={t("Abrir com o Windows")} k="start_with_windows" p={p} save={save} />
      <SendToSetting />
      <Toggle label={t("Atalho global Ctrl+Alt+P")} hint={t("Traz o Ponte para a frente de qualquer lugar, mesmo na bandeja.")} k="global_shortcut" p={p} save={save} />
      <Toggle label={t("Procurar atualizações sozinho")} hint={t("Uma vez por dia; nada é instalado sem você pedir.")} k="auto_update" p={p} save={save} />
      <Toggle label={t("Abrir só na bandeja")} hint={t("Ao abrir com o Windows, a janela fica fechada até clicar no ícone.")} k="start_minimized" p={p} save={save} disabled={!p.start_with_windows} />
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}

function useSaver(): [Preferences, (k: BoolKey, v: boolean) => void, string | null, (p: Preferences) => void] {
  const [p, saveP] = usePreferences();
  const [error, setError] = useState<string | null>(null);
  const saveAll = (next: Preferences) => {
    setError(null);
    void saveP(next).catch((e: unknown) => setError(errorText(e)));
  };
  return [p, (k, v) => saveAll({ ...p, [k]: v }), error, saveAll];
}
