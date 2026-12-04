// "Relatar problema": junta os registros do app (que não guardam conteúdo de mensagens, nomes nem números), a versão,
// o Windows e o que a pessoa escrever num .zip em Downloads. Nada é enviado: ela decide se manda e para quem. Se o app
// caiu na última vez, uma faixa oferece relatar.
import { useEffect, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { Icon } from "../../ui/Icon";

const ISSUES = "https://github.com/WEG0N/Ponte-Messenger/issues/new";

export function ReportProblemDialog({ crashed = false, onClose }: { crashed?: boolean; onClose: () => void }) {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [onClose]);
  const make = () => {
    setBusy(true);
    setError(null);
    void commands
      .problemReport(text)
      .then(setSaved)
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4" onMouseDown={onClose}>
      <div role="dialog" aria-label={t("Relatar problema")} className="flex w-[30rem] max-w-full flex-col gap-3 rounded-2xl border border-border bg-surface p-5 shadow-2xl" onMouseDown={(e) => e.stopPropagation()}>
        <h2 className="m-0 text-base font-semibold">{t("Relatar problema")}</h2>
        {saved ? (
          <>
            <p className="m-0 text-sm">{t("O relatório foi salvo em Downloads e o Explorador abriu com ele selecionado:")}</p>
            <p className="m-0 break-all rounded-lg bg-surface-2 px-3 py-2 text-xs">{saved}</p>
            <p className="m-0 text-sm text-muted">
              {t("Para mandar, anexe o arquivo numa mensagem para quem cuida do Ponte ou abra um relato no GitHub:")}{" "}
              <a
                href={ISSUES}
                rel="noreferrer"
                className="text-accent underline"
                onClick={(e) => {
                  e.preventDefault();
                  void commands.openExternal(ISSUES).catch(() => {});
                }}
              >
                {t("abrir um relato")}
              </a>
            </p>
            <button type="button" className="self-end rounded-lg bg-accent px-4 py-1.5 text-sm font-medium text-on-accent" onClick={onClose}>
              {t("Fechar")}
            </button>
          </>
        ) : (
          <>
            <p className="m-0 text-sm text-muted">
              {crashed
                ? t("O Ponte fechou sozinho da última vez. O relatório ajuda a descobrir o motivo.")
                : t("Conte o que aconteceu. O Ponte junta isso aos registros do app num arquivo em Downloads.")}
            </p>
            <textarea
              autoFocus
              value={text}
              maxLength={4000}
              rows={5}
              placeholder={t("O que você estava fazendo e o que deu errado?")}
              aria-label={t("O que aconteceu")}
              className="resize-none rounded-xl border border-border bg-surface-2 p-3 text-sm outline-none ring-accent focus:ring-2"
              onChange={(e) => setText(e.target.value)}
            />
            <p className="m-0 flex gap-2 text-xs text-muted">
              <Icon name="lock" size={14} />
              {t("Os registros não guardam o conteúdo das mensagens, nomes nem números. Nada é enviado: você escolhe se manda o arquivo.")}
            </p>
            {error && <p className="m-0 text-xs text-danger">{error}</p>}
            <div className="flex justify-end gap-2">
              <button type="button" className="rounded-lg px-3 py-1.5 text-sm hover:bg-surface-2" onClick={onClose}>
                {t("Cancelar")}
              </button>
              <button type="button" disabled={busy} className="rounded-lg bg-accent px-4 py-1.5 text-sm font-medium text-on-accent disabled:opacity-60" onClick={make}>
                {busy ? t("Gerando…") : t("Gerar relatório")}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

/** Faixa depois de uma queda: oferece relatar ou dispensar. */
export function CrashBanner() {
  const [pending, setPending] = useState(false);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    void commands.crashPending().then(setPending).catch(() => {});
  }, []);
  if (!pending && !open) return null;
  return (
    <>
      {pending && (
        <div role="status" className="flex items-center gap-3 bg-warn/15 px-4 py-2 text-sm">
          <Icon name="alert" size={18} />
          <span className="min-w-0 flex-1">{t("O Ponte fechou sozinho da última vez.")}</span>
          <button type="button" className="rounded-lg bg-accent px-3 py-1 text-xs font-medium text-on-accent" onClick={() => setOpen(true)}>
            {t("Relatar problema")}
          </button>
          <button
            type="button"
            className="rounded-lg px-2 py-1 text-xs text-muted hover:text-text"
            onClick={() => {
              setPending(false);
              void commands.dismissCrash().catch(() => {});
            }}
          >
            {t("Dispensar")}
          </button>
        </div>
      )}
      {open && (
        <ReportProblemDialog
          crashed
          onClose={() => {
            setOpen(false);
            void commands.crashPending().then(setPending).catch(() => setPending(false));
          }}
        />
      )}
    </>
  );
}
