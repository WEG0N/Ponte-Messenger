// Notas da atualização (Configurações): o que mudou em cada versão, da mais nova para a mais antiga, no idioma da
// interface. A versão em uso vem aberta; as outras abrem com um clique. Mesmo texto do CHANGELOG e da janela "O que há
// de novo".
import changelog from "../../generated/changelog.json";
import { currentLang, t } from "../../lib/i18n";
import { compareVersions, type Release } from "../../lib/whatsnew";
import { Notes } from "../update/WhatsNew";

export function ReleaseNotes({ version }: { version: string }) {
  const list = [...(changelog as Release[])].sort((a, b) => compareVersions(b.version, a.version));
  const en = currentLang() === "en";
  return (
    <div className="flex flex-col gap-2">
      {list.map((r) => {
        const current = r.version === version;
        return (
          <details key={r.version} open={current} className="group rounded-xl border border-border bg-surface px-4 py-2.5">
            <summary className="flex cursor-pointer list-none items-center gap-2 text-sm font-medium [&::-webkit-details-marker]:hidden">
              <span className="text-muted transition-transform group-open:rotate-90" aria-hidden>
                ›
              </span>
              {t("Versão {0}", { 0: r.version })}
              {current && <span className="rounded-full bg-accent-soft px-2 py-0.5 text-xs font-semibold text-accent">{t("em uso")}</span>}
            </summary>
            <div className="pb-1 pt-3">
              <Notes notes={en ? (r.notes_en ?? r.notes) : r.notes} />
            </div>
          </details>
        );
      })}
    </div>
  );
}
