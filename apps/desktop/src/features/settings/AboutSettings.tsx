// Sobre (L11): versão, aviso de cliente não oficial e licenças de terceiros (com busca).
import { useMemo, useState } from "react";
import { ReportProblemDialog } from "./ReportProblem";
import { AGPL_URL, allComponents, filterComponents, sourceUrl, webUrl } from "../../lib/licenses";
import { commands } from "../../lib/ipc/bindings";
import { UpdateCheck } from "../update/Update";

/** Abre no navegador do Windows (a janela do app não navega para fora). */
const openLink = (e: React.MouseEvent<HTMLAnchorElement>) => {
  e.preventDefault();
  void commands.openExternal(e.currentTarget.href).catch(() => {});
};
import { t } from "../../lib/i18n";

export function AboutSettings({ version }: { version: string }) {
  const [open, setOpen] = useState(false);
  const [report, setReport] = useState(false);
  const [q, setQ] = useState("");
  const all = useMemo(allComponents, []);
  const list = useMemo(() => filterComponents(all, q), [all, q]);
  const source = sourceUrl();
  return (
    <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
      <div>
        <span className="font-medium">{t("Ponte Messenger")}</span> <span className="text-muted">{t("versão")} {version}</span>
      </div>
      <p className="m-0 text-xs text-muted">
        {t("Cliente independente para Windows. Não é um produto oficial do WhatsApp nem da Meta, e não tem ligação com eles. As mensagens continuam cifradas de ponta a ponta pela mesma criptografia do protocolo; neste computador, o banco e a mídia ficam cifrados.")}
      </p>
      <p className="m-0 text-xs text-muted">
        {t("O código do Ponte é MIT. O programa, com todas as dependências, é distribuído nos termos da")}{" "}
        <a href={AGPL_URL} onClick={openLink} rel="noreferrer" className="underline">
          {t("GNU AGPL-3.0")}
        </a>
        {t(", e o código-fonte completo de cada versão fica disponível")}{" "}
        {source ? (
          <a href={source} onClick={openLink} rel="noreferrer" className="underline">
            {t("neste endereço")}
          </a>
        ) : (
          t("junto com o instalador")
        )}
        .
      </p>
      <UpdateCheck version={version} />
      <button type="button" className="self-start rounded-lg px-2 py-1 text-xs text-accent hover:bg-surface" onClick={() => setReport(true)}>
        {t("Relatar problema…")}
      </button>
      {report && <ReportProblemDialog onClose={() => setReport(false)} />}
      <button type="button" className="self-start rounded-lg px-2 py-1 text-xs hover:bg-surface" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        {open ? t("Esconder") : t("Ver")} {t("licenças de terceiros (")}{all.length})
      </button>
      {open && (
        <>
          <input
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder={t("Buscar por nome ou licença")}
            aria-label={t("Buscar licenças")}
            className="rounded-lg bg-surface px-2 py-1.5 text-sm outline-none ring-accent focus:ring-2"
          />
          <ul className="m-0 max-h-72 list-none overflow-y-auto p-0 text-xs">
            {list.map((c) => {
              const url = webUrl(c.url);
              return (
                <li key={`${c.name}@${c.version}`} className="flex items-center gap-2 border-b border-border py-1 last:border-0">
                  <span className="min-w-0 flex-1 truncate">
                    {url ? (
                      <a href={url} onClick={openLink} rel="noreferrer" className="hover:underline">
                        {c.name}
                      </a>
                    ) : (
                      c.name
                    )}{" "}
                    <span className="text-muted">{c.version}</span>
                  </span>
                  <span className="shrink-0 text-muted">{c.license}</span>
                </li>
              );
            })}
          </ul>
        </>
      )}
    </div>
  );
}
