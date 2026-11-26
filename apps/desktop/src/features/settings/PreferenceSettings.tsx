// Preferências deste computador: notificações por tipo, prévia e som (L02); Enter envia e corretor (L04); tamanho
// da interface (L03); iniciar com o Windows (L10). Valem na hora.
import { useState } from "react";
import type { Preferences_Serialize as Preferences } from "../../lib/ipc/bindings";
import { usePreferences, ZOOM_OPTIONS } from "../../lib/prefs";
import { ShortcutsDialog } from "../shortcuts/ShortcutsDialog";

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

export function NotificationSettings() {
  const [p, save, error] = useSaver();
  return (
    <div className={card}>
      <Toggle label="Conversas individuais" k="notify_messages" p={p} save={save} />
      <Toggle label="Grupos" hint="Menções a você avisam mesmo com o grupo silenciado." k="notify_groups" p={p} save={save} />
      <Toggle label="Chamadas" hint="A janela da chamada aparece de qualquer jeito." k="notify_calls" p={p} save={save} />
      <Toggle label="Mostrar o texto da mensagem" k="notify_preview" p={p} save={save} />
      <Toggle label="Som" k="notify_sound" p={p} save={save} />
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
      <Toggle label="Enter envia a mensagem" hint={p.enter_sends ? "Shift+Enter quebra a linha." : "Ctrl+Enter envia; Enter quebra a linha."} k="enter_sends" p={p} save={save} />
      <Toggle label="Corretor ortográfico" k="spellcheck" p={p} save={save} />
      <button type="button" className="self-start rounded-lg px-2 py-1 text-xs hover:bg-surface" onClick={() => setKeys(true)}>
        Ver atalhos de teclado (Ctrl+/)
      </button>
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}

export function ZoomSetting() {
  const [p, , error, saveAll] = useSaver();
  return (
    <label className="flex items-center justify-between gap-3 rounded-xl bg-surface-2 p-3 text-sm">
      <span>Tamanho da interface</span>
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

export function StartupSettings() {
  const [p, save, error] = useSaver();
  return (
    <div className={card}>
      <Toggle label="Abrir com o Windows" k="start_with_windows" p={p} save={save} />
      <Toggle label="Abrir só na bandeja" hint="Ao abrir com o Windows, a janela fica fechada até clicar no ícone." k="start_minimized" p={p} save={save} disabled={!p.start_with_windows} />
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}

function useSaver(): [Preferences, (k: BoolKey, v: boolean) => void, string | null, (p: Preferences) => void] {
  const [p, saveP] = usePreferences();
  const [error, setError] = useState<string | null>(null);
  const saveAll = (next: Preferences) => {
    setError(null);
    void saveP(next).catch((e: unknown) => setError(String(e)));
  };
  return [p, (k, v) => saveAll({ ...p, [k]: v }), error, saveAll];
}
