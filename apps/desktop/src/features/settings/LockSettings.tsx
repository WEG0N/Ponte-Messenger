// Bloqueio do app (K09): desligado, Windows Hello ou senha, e quando travar. Trocar ou tirar a senha pede a atual.
import { useEffect, useState } from "react";
import { commands, events, type LockMode, type LockState } from "../../lib/ipc/bindings";
import { IDLE_OPTIONS } from "../../lib/lock";
import { errorText, t } from "../../lib/i18n";

export function LockSettings() {
  const [s, setS] = useState<LockState | null>(null);
  const [hello, setHello] = useState(false);
  const [mode, setMode] = useState<LockMode>("off");
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [current, setCurrent] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);

  useEffect(() => {
    void commands.lockState().then((x) => {
      setS(x);
      setMode(x.mode);
    });
    void commands.helloReady().then(setHello).catch(() => {});
    const un = events.lockStateEvent.listen((e) => setS(e.payload));
    return () => {
      void un.then((f) => f());
    };
  }, []);
  if (!s) return null;

  const needsCurrent = s.mode === "password" && (mode !== "password" || pw !== "");
  const newPassword = mode === "password" && (s.mode !== "password" || pw !== "");
  const mismatch = newPassword && pw !== pw2;
  const short = newPassword && Array.from(pw).length < 4;
  const dirty = mode !== s.mode || pw !== "";

  const save = (idle = s.idle_minutes) => {
    setBusy(true);
    setError(null);
    setNote(null);
    void commands
      .setLock(mode, newPassword ? pw : null, needsCurrent ? current : null, idle)
      .then(() => {
        setPw("");
        setPw2("");
        setCurrent("");
        setNote(mode === "off" ? t("Bloqueio desligado.") : t("Bloqueio salvo."));
      })
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };

  const input = "rounded-lg bg-surface px-2 py-1.5 text-sm outline-none ring-accent focus:ring-2";
  return (
    <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
      <label className="flex items-center justify-between gap-3">
        <span className="font-medium">{t("Bloquear o app com")}</span>
        <select className="rounded-lg bg-surface px-2 py-1.5" value={mode} disabled={busy} onChange={(e) => setMode(e.target.value as LockMode)}>
          <option value="off">{t("Nada (desligado)")}</option>
          <option value="hello" disabled={!hello}>
            {t("Windows Hello")}{hello ? "" : t(" (não configurado)")}
          </option>
          <option value="password">{t("Senha")}</option>
        </select>
      </label>
      {mode === "password" && (
        <div className="flex flex-col gap-1.5">
          <input type="password" className={input} placeholder={s.mode === "password" ? t("Nova senha (deixe vazio para manter)") : t("Senha (mínimo 4 caracteres)")} value={pw} onChange={(e) => setPw(e.target.value)} aria-label={t("Nova senha")} />
          {pw !== "" && <input type="password" className={input} placeholder={t("Repita a senha")} value={pw2} onChange={(e) => setPw2(e.target.value)} aria-label={t("Repita a senha")} />}
        </div>
      )}
      {needsCurrent && <input type="password" className={input} placeholder={t("Senha atual")} value={current} onChange={(e) => setCurrent(e.target.value)} aria-label={t("Senha atual")} />}
      {mismatch && pw2 !== "" && <p className="m-0 text-xs text-danger">{t("As senhas não são iguais.")}</p>}
      {dirty && (
        <button type="button" disabled={busy || mismatch || short || (needsCurrent && !current)} className="self-start rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50" onClick={() => save()}>
          {t("Salvar bloqueio")}
        </button>
      )}
      {s.mode !== "off" && (
        <>
          <label className="flex items-center justify-between gap-3">
            <span>{t("Travar")}</span>
            <select className="rounded-lg bg-surface px-2 py-1.5" value={s.idle_minutes} disabled={busy || dirty} onChange={(e) => save(Number(e.target.value))}>
              {IDLE_OPTIONS.map((o) => (
                <option key={o.min} value={o.min}>
                  {o.label}
                </option>
              ))}
            </select>
          </label>
          <button type="button" className="self-start rounded-lg px-2 py-1 text-xs hover:bg-surface" onClick={() => void commands.lockNow().catch((e: unknown) => setError(errorText(e)))}>
            {t("Bloquear agora")}
          </button>
          <p className="m-0 text-xs text-muted">{t("Travado, o app não mostra conversas nem mídia, e os avisos não mostram o texto das mensagens.")}</p>
        </>
      )}
      {note && <p className="m-0 text-xs text-ok">{note}</p>}
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}
