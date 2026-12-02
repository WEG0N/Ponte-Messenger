// Janela "O que há de novo": na primeira abertura depois de atualizar, com as notas do CHANGELOG das versões novas.
// As notas são texto simples com itens "- " e trechos **em destaque** (o formato do CHANGELOG.md).
import { useEffect, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import { currentLang, t } from "../../lib/i18n";
import { takeWhatsNew, type Release } from "../../lib/whatsnew";

function Inline({ text }: { text: string }) {
  return (
    <>
      {text.split(/(\*\*[^*]+\*\*)/g).map((p, i) =>
        p.startsWith("**") && p.endsWith("**") ? <strong key={i}>{p.slice(2, -2)}</strong> : <span key={i}>{p}</span>,
      )}
    </>
  );
}

export function Notes({ notes }: { notes: string }) {
  // Junta as linhas continuadas (recuo) ao item anterior.
  const blocks: string[] = [];
  for (const line of notes.split("\n")) {
    if (/^\s{2,}\S/.test(line) && blocks.length) blocks[blocks.length - 1] += " " + line.trim();
    else if (line.trim()) blocks.push(line.trim());
  }
  return (
    <div className="flex flex-col gap-2 text-sm">
      {blocks.map((b, i) =>
        b.startsWith("- ") ? (
          <div key={i} className="flex gap-2">
            <span aria-hidden className="text-accent">•</span>
            <span>
              <Inline text={b.slice(2)} />
            </span>
          </div>
        ) : (
          <p key={i} className="m-0 text-muted">
            <Inline text={b} />
          </p>
        ),
      )}
    </div>
  );
}

export function WhatsNew() {
  const [list, setList] = useState<Release[]>([]);
  useEffect(() => {
    void commands
      .appStatus()
      .then((s) => setList(takeWhatsNew(s.version)))
      .catch(() => {});
  }, []);
  if (list.length === 0) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6" onClick={() => setList([])}>
      <div role="dialog" aria-modal="true" aria-label={t("O que há de novo")} className="flex max-h-full w-full max-w-lg flex-col gap-3 rounded-2xl bg-surface p-5 shadow-xl" onClick={(e) => e.stopPropagation()}>
        <h2 className="m-0 text-lg font-semibold">{t("O que há de novo")}</h2>
        <div className="flex min-h-0 flex-col gap-4 overflow-y-auto">
          {list.map((r) => (
            <section key={r.version} className="flex flex-col gap-2">
              <h3 className="m-0 text-sm font-semibold text-muted">{t("Versão {0}", { 0: r.version })}</h3>
              <Notes notes={currentLang() === "en" ? (r.notes_en ?? r.notes) : r.notes} />
            </section>
          ))}
        </div>
        <button type="button" className="self-end rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-on-accent" onClick={() => setList([])}>
          {t("Entendi")}
        </button>
      </div>
    </div>
  );
}
