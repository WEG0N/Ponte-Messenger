// Várias contas neste computador (A10): uma em uso por vez; trocar ou adicionar reabre o app na outra conta.
import { useEffect, useState } from "react";
import { commands, type AccountsView } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";

const accountName = (id: number) => t("Conta {0}", { 0: id + 1 });

function useAccounts() {
  const [data, setData] = useState<AccountsView | null>(null);
  const load = () => {
    void commands
      .accounts()
      .then((d) => setData(d))
      .catch(() => setData(null));
  };
  useEffect(() => {
    load();
  }, []);
  return { data, load };
}

/** Nas configurações: as contas, trocar, adicionar e remover. */
export function AccountSettings() {
  const { data, load } = useAccounts();
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  if (!data) return null;
  const run = (p: Promise<unknown>) => {
    setBusy(true);
    setError(null);
    void p
      .then(() => load())
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="flex flex-col gap-2">
      <ul className="m-0 flex list-none flex-col divide-y divide-border rounded-xl bg-surface-2 p-0 text-sm">
        {data.items.map((id) => (
          <li key={id} className="flex items-center gap-2 px-3 py-2.5">
            <span className="min-w-0 flex-1">
              {accountName(id)}
              {id === data.active && <span className="ml-2 text-xs text-muted">{t("em uso")}</span>}
            </span>
            {id !== data.active && (
              <>
                <button type="button" disabled={busy} className="rounded px-2 py-0.5 text-xs font-medium text-accent hover:bg-surface" onClick={() => run(commands.switchAccount(id))}>
                  {t("Usar")}
                </button>
                {id !== 0 && (
                  <button type="button" disabled={busy} className="rounded px-2 py-0.5 text-xs text-danger hover:bg-surface" onClick={() => setRemoving(id)}>
                    {t("Remover")}
                  </button>
                )}
              </>
            )}
          </li>
        ))}
      </ul>
      {removing != null && (
        <div className="flex flex-col gap-2 rounded-xl border border-danger/40 bg-surface-2 p-3 text-sm">
          <p className="m-0">
            {t("Os dados da {0} são apagados deste computador. Se ela estiver vinculada, remova este computador também no celular, em Dispositivos conectados.", { 0: accountName(removing) })}
          </p>
          <div className="flex gap-2">
            <button
              type="button"
              disabled={busy}
              className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white disabled:opacity-50"
              onClick={() => {
                const id = removing;
                setRemoving(null);
                run(commands.removeAccount(id));
              }}
            >
              {t("Remover")}
            </button>
            <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface" onClick={() => setRemoving(null)}>
              {t("Cancelar")}
            </button>
          </div>
        </div>
      )}
      {adding ? (
        <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
          <p className="m-0">{t("O app reabre para vincular outra conta. A conta atual continua salva neste computador e volta quando você a escolher aqui.")}</p>
          <div className="flex gap-2">
            <button type="button" disabled={busy} className="rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50" onClick={() => run(commands.addAccount())}>
              {t("Continuar")}
            </button>
            <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface" onClick={() => setAdding(false)}>
              {t("Cancelar")}
            </button>
          </div>
        </div>
      ) : (
        data.items.length < data.max && (
          <button type="button" className="self-start rounded-lg px-2 py-1 text-sm font-medium text-accent hover:bg-surface-2" onClick={() => setAdding(true)}>
            {t("Adicionar conta")}
          </button>
        )
      )}
      {error && (
        <p role="alert" className="m-0 text-xs text-danger">
          {error}
        </p>
      )}
    </div>
  );
}

/** Na tela de vinculação: voltar para outra conta já vinculada neste computador. */
export function OtherAccounts() {
  const { data } = useAccounts();
  const [error, setError] = useState<string | null>(null);
  if (!data || data.items.length < 2) return null;
  return (
    <div className="flex flex-wrap items-center gap-2 text-sm">
      <span className="text-muted">{t("Ou use outra conta deste computador:")}</span>
      {data.items
        .filter((id) => id !== data.active)
        .map((id) => (
          <button
            key={id}
            type="button"
            className="rounded-lg px-2 py-1 font-medium text-accent hover:bg-surface-2"
            onClick={() => void commands.switchAccount(id).catch((e: unknown) => setError(errorText(e)))}
          >
            {accountName(id)}
          </button>
        ))}
      {error && (
        <p role="alert" className="m-0 w-full text-xs text-danger">
          {error}
        </p>
      )}
    </div>
  );
}
