// Tela de desbloqueio (K09): nada do app aparece antes de desbloquear. Windows Hello abre sozinho quando é o modo
// escolhido; com senha, o Windows Hello fica como alternativa (se disponível). Esqueceu: desconectar apaga os dados
// deste computador (a conta continua no celular).
import { useEffect, useRef, useState } from "react";
import { commands, type LockState } from "../../lib/ipc/bindings";
import { BrandMark } from "../../ui/Brand";
import { Icon } from "../../ui/Icon";
import { errorText, t } from "../../lib/i18n";

export function LockScreen({ state }: { state: LockState }) {
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [forgot, setForgot] = useState(false);
  const tried = useRef(false);

  const hello = async () => {
    setBusy(true);
    setError(null);
    try {
      const ok = await commands.unlockWithHello();
      if (!ok) setError(t("Não foi possível confirmar pelo Windows Hello."));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    if (state.mode === "hello" && state.hello_available && !tried.current) {
      tried.current = true;
      void hello();
    }
  }, [state.mode, state.hello_available]);

  return (
    <main className="flex h-full flex-col items-center justify-center gap-5 bg-bg p-6" aria-label={t("App bloqueado")}>
      <BrandMark size={44} />
      <div className="flex items-center gap-2 text-lg font-semibold">
        <Icon name="lock" size={18} /> {t("Ponte Messenger bloqueado")}
      </div>
      {state.mode === "password" && (
        <form
          className="flex w-full max-w-xs flex-col gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            if (!pw) return;
            setBusy(true);
            setError(null);
            void commands
              .unlockWithPassword(pw)
              .then((ok) => {
                if (!ok) setError(t("Senha incorreta."));
                setPw("");
              })
              .catch((e: unknown) => setError(errorText(e)))
              .finally(() => setBusy(false));
          }}
        >
          <input
            type="password"
            autoFocus
            value={pw}
            onChange={(e) => setPw(e.target.value)}
            placeholder={t("Senha")}
            aria-label={t("Senha do app")}
            className="rounded-lg border border-border bg-surface px-3 py-2 text-sm outline-none ring-accent focus:ring-2"
          />
          <button type="submit" disabled={busy || !pw} className="rounded-lg bg-accent px-3 py-2 text-sm font-medium text-on-accent disabled:opacity-50">
            {t("Desbloquear")}
          </button>
        </form>
      )}
      {state.hello_available && (
        <button type="button" disabled={busy} className="rounded-lg px-3 py-2 text-sm hover:bg-surface-2 disabled:opacity-50" onClick={() => void hello()}>
          {state.mode === "password" ? t("Usar o Windows Hello") : t("Desbloquear com o Windows Hello")}
        </button>
      )}
      {state.mode === "hello" && !state.hello_available && (
        <p className="m-0 max-w-sm text-center text-sm text-muted">{t("O Windows Hello não está disponível agora. Configure-o nas configurações do Windows, ou desconecte este computador.")}</p>
      )}
      {error && (
        <p className="m-0 text-sm text-danger" role="alert">
          {error}
        </p>
      )}
      {forgot ? (
        <div className="flex max-w-sm flex-col items-center gap-2 text-center text-xs text-muted">
          <p className="m-0">{t("Desconectar apaga as conversas e a mídia deste computador. A conta continua no celular, e dá para vincular de novo.")}</p>
          <div className="flex gap-2">
            <button type="button" className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white" onClick={() => void commands.forgetLock().catch((e: unknown) => setError(errorText(e)))}>
              {t("Desconectar e apagar")}
            </button>
            <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={() => setForgot(false)}>
              {t("Cancelar")}
            </button>
          </div>
        </div>
      ) : (
        <button type="button" className="text-xs text-muted underline" onClick={() => setForgot(true)}>
          {t("Não consigo desbloquear")}
        </button>
      )}
    </main>
  );
}
