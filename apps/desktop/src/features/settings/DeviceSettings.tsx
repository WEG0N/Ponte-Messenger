// Dispositivos das chamadas (J05): microfone, alto-falante e câmera. Módulo próprio para a janela da chamada
// carregar sem trazer o resto das configurações.
import { useEffect, useState } from "react";
import { commands, type CallDevices, type DevicePrefs } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";

/** Dispositivos das chamadas (J05): valem na hora, também na chamada em andamento. */
export function DeviceSettings() {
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
        <p className="m-0 text-xs text-muted">{t("Vale na hora, também numa chamada em andamento.")}</p>
        <button type="button" className="text-xs text-muted hover:text-text" onClick={load}>
          {t("Atualizar lista")}
        </button>
      </div>
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}
