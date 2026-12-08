// Dispositivos das chamadas (J05): microfone, alto-falante e câmera. Módulo próprio para a janela da chamada
// carregar sem trazer o resto das configurações.
import { useEffect, useState } from "react";
import { commands, type CallDevices, type DevicePrefs } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { usePreferences } from "../../lib/prefs";

/** Dispositivos das chamadas (J05): valem na hora, também na chamada em andamento. */
export function DeviceSettings() {
  const [d, setD] = useState<CallDevices | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [p, savePrefs] = usePreferences();
  // Teste de som: "speaker" tocando, "mic" escutando; o resultado fica numa linha abaixo dos botões.
  const [testing, setTesting] = useState<"speaker" | "mic" | null>(null);
  const [result, setResult] = useState<string | null>(null);
  const testSpeaker = () => {
    setTesting("speaker");
    setResult(null);
    commands
      .testSpeaker()
      .then(() => setResult(t("Tocou um bipe? Se não ouviu nada, escolha outro alto-falante acima ou confira o volume do Windows.")))
      .catch((e: unknown) => setResult(errorText(e)))
      .finally(() => setTesting(null));
  };
  const testMic = () => {
    setTesting("mic");
    setResult(null);
    commands
      .testMic()
      .then((level) =>
        setResult(
          level >= 5
            ? t("O microfone captou sua voz (nível {0}%).", { 0: level })
            : level > 0
              ? t("O microfone captou muito pouco (nível {0}%). Fale mais perto ou escolha outro microfone.", { 0: level })
              : t("O microfone não captou nada. Escolha outro acima ou confira se o Windows permite o acesso ao microfone."),
        ),
      )
      .catch((e: unknown) => setResult(errorText(e)))
      .finally(() => setTesting(null));
  };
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
      <div className="flex flex-wrap items-center gap-2">
        <button type="button" className="rounded-lg bg-surface px-2.5 py-1 text-xs hover:bg-black/5 disabled:opacity-60" disabled={testing !== null} onClick={testSpeaker}>
          {testing === "speaker" ? t("Tocando…") : t("Testar alto-falante")}
        </button>
        <button type="button" className="rounded-lg bg-surface px-2.5 py-1 text-xs hover:bg-black/5 disabled:opacity-60" disabled={testing !== null} onClick={testMic}>
          {testing === "mic" ? t("Fale algo… (3 s)") : t("Testar microfone")}
        </button>
      </div>
      {result && (
        <p className="m-0 text-xs text-muted" role="status">
          {result}
        </p>
      )}
      <label className="flex items-center justify-between gap-3">
        <span>
          <span className="block font-medium">{t("Reduzir ruído do microfone")}</span>
          <span className="text-xs text-muted">{t("Tira ventilador, teclado e barulho de fundo da sua voz, no próprio computador.")}</span>
        </span>
        <input
          type="checkbox"
          checked={p.noise_suppression}
          onChange={(e) => void savePrefs({ ...p, noise_suppression: e.target.checked }).catch((err: unknown) => setError(errorText(err)))}
        />
      </label>
      <label className="flex items-center justify-between gap-3">
        <span>
          <span className="block font-medium">{t("Desfocar o fundo da câmera")}</span>
          <span className="text-xs text-muted">{t("Borra o que está atrás de você no vídeo. O recorte é feito no próprio computador.")}</span>
        </span>
        <input
          type="checkbox"
          checked={p.background_blur}
          onChange={(e) => void savePrefs({ ...p, background_blur: e.target.checked }).catch((err: unknown) => setError(errorText(err)))}
        />
      </label>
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
