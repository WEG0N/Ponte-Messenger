// Respostas rápidas (C32). Conta comercial: criar, editar e apagar, sincronizado com o celular. Conta comum:
// respostas prontas pessoais, que ficam só neste computador (o celular não tem esse recurso).
import { useEffect, useState } from "react";
import { commands, type QuickRepliesView } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";

const input = "rounded-lg bg-surface px-2 py-1.5 text-sm outline-none ring-accent focus:ring-2";

export function QuickReplySettings() {
  const [data, setData] = useState<QuickRepliesView | null>(null);
  const [form, setForm] = useState<{ id: string | null; shortcut: string; message: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = () => {
    void commands
      .quickReplies()
      .then((d) => setData(d))
      .catch(() => setData(null));
  };
  useEffect(() => {
    load();
  }, []);
  if (!data) return null;

  const run = (p: Promise<unknown>, done?: () => void) => {
    setBusy(true);
    setError(null);
    void p
      .then(() => {
        done?.();
        load();
      })
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };

  return (
    <section className="flex flex-col gap-3">
      <h2 className="m-0 text-xs font-semibold uppercase tracking-wide text-muted">{t("Respostas rápidas")}</h2>
      <p className="m-0 text-xs text-muted">{t("Digite / no começo da mensagem para usar uma resposta rápida.")}</p>
      {!data.business && <p className="m-0 text-xs text-muted">{t("Ficam só neste computador e não aparecem no celular.")}</p>}
      {data.items.length === 0 && <p className="m-0 text-sm text-muted">{t("Nenhuma resposta rápida.")}</p>}
      {data.items.length > 0 && (
        <ul className="m-0 flex list-none flex-col gap-1 p-0">
          {data.items.map((q) => (
            <li key={q.id} className="flex items-start gap-2 rounded-lg bg-surface-2 px-3 py-2 text-sm">
              <span className="min-w-0 flex-1">
                <span className="block font-medium">/{q.shortcut}</span>
                <span className="line-clamp-2 block whitespace-pre-wrap text-xs text-muted">{q.message}</span>
              </span>
              <button
                type="button"
                disabled={busy}
                className="shrink-0 rounded px-1.5 py-0.5 text-xs text-accent hover:bg-surface"
                onClick={() => setForm({ id: q.id, shortcut: q.shortcut, message: q.message })}
              >
                {t("Editar")}
              </button>
              <button
                type="button"
                disabled={busy}
                className="shrink-0 rounded px-1.5 py-0.5 text-xs text-danger hover:bg-surface"
                onClick={() => run(commands.deleteQuickReply(q.id))}
              >
                {t("Apagar")}
              </button>
            </li>
          ))}
        </ul>
      )}
      {form ? (
        <div className="flex flex-col gap-1.5">
          <input
            className={input}
            placeholder={t("Atalho (sem espaços)")}
            aria-label={t("Atalho")}
            maxLength={26}
            value={form.shortcut}
            onChange={(e) => setForm({ ...form, shortcut: e.target.value })}
          />
          <textarea
            className={`${input} min-h-[72px] resize-y`}
            placeholder={t("Texto da resposta")}
            aria-label={t("Texto da resposta")}
            value={form.message}
            onChange={(e) => setForm({ ...form, message: e.target.value })}
          />
          <div className="flex gap-2">
            <button
              type="button"
              disabled={busy || !form.shortcut.trim() || !form.message.trim()}
              className="rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-on-accent disabled:opacity-50"
              onClick={() => run(commands.saveQuickReply(form.id, form.shortcut, form.message), () => setForm(null))}
            >
              {t("Salvar")}
            </button>
            <button type="button" className="rounded-lg px-3 py-1.5 text-sm hover:bg-surface-2" onClick={() => setForm(null)}>
              {t("Cancelar")}
            </button>
          </div>
        </div>
      ) : (
        <button
          type="button"
          className="self-start rounded-lg px-2 py-1 text-sm font-medium text-accent hover:bg-surface-2"
          onClick={() => setForm({ id: null, shortcut: "", message: "" })}
        >
          {t("Nova resposta rápida")}
        </button>
      )}
      {error && (
        <p role="alert" className="m-0 text-xs text-danger">
          {error}
        </p>
      )}
    </section>
  );
}
