// Agendar mensagem: o texto (o que já estava na caixa vem junto) e quando enviar. Este computador envia na hora
// marcada; se o Ponte estiver fechado, sai assim que ele abrir. Também mostra as agendadas da conversa, com cancelar.
import { useEffect, useMemo, useState } from "react";
import { commands, events, type ScheduledView } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { stamp } from "../../lib/exportChat";

/** Valor de um campo datetime-local para o instante `ms` (hora local, sem segundos). */
export function localInput(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** Atalhos de horário: daqui a 1 hora, amanhã às 9h e às 18h. */
export function quickTimes(now: number): { label: string; ms: number }[] {
  const at = (days: number, h: number) => {
    const d = new Date(now);
    d.setDate(d.getDate() + days);
    d.setHours(h, 0, 0, 0);
    return d.getTime();
  };
  const hour = Math.ceil((now + 3_600_000) / 60_000) * 60_000;
  return [
    { label: t("Daqui a 1 hora"), ms: hour },
    { label: t("Amanhã às 9h"), ms: at(1, 9) },
    { label: t("Amanhã às 18h"), ms: at(1, 18) },
  ];
}

export function ScheduleDialog({ chat, initial, onClose, onScheduled }: { chat: string; initial: string; onClose: () => void; onScheduled: () => void }) {
  const now = useMemo(() => Date.now(), []);
  const [text, setText] = useState(initial);
  const [when, setWhen] = useState(localInput(quickTimes(now)[0]!.ms));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [onClose]);
  const due = new Date(when).getTime();
  const save = () => {
    setBusy(true);
    setError(null);
    void commands
      .scheduleMessage(chat, text, due)
      .then(() => {
        onScheduled();
        onClose();
      })
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4" onMouseDown={onClose}>
      <div role="dialog" aria-label={t("Agendar mensagem")} className="flex w-[26rem] max-w-full flex-col gap-3 rounded-2xl border border-border bg-surface p-5 shadow-2xl" onMouseDown={(e) => e.stopPropagation()}>
        <h2 className="m-0 text-base font-semibold">{t("Agendar mensagem")}</h2>
        <textarea
          autoFocus
          value={text}
          rows={4}
          maxLength={65536}
          placeholder={t("Escreva a mensagem")}
          aria-label={t("Mensagem")}
          className="resize-none rounded-xl border border-border bg-surface-2 p-3 text-sm outline-none ring-accent focus:ring-2"
          onChange={(e) => setText(e.target.value)}
        />
        <div className="flex flex-wrap gap-1.5">
          {quickTimes(now).map((q) => (
            <button key={q.label} type="button" className="rounded-full bg-surface-2 px-3 py-1 text-xs hover:bg-accent-soft" onClick={() => setWhen(localInput(q.ms))}>
              {q.label}
            </button>
          ))}
        </div>
        <label className="flex items-center justify-between gap-3 text-sm">
          <span>{t("Enviar em")}</span>
          <input
            type="datetime-local"
            value={when}
            min={localInput(now + 60_000)}
            className="rounded-lg border border-border bg-surface px-2 py-1 text-sm"
            onChange={(e) => setWhen(e.target.value)}
          />
        </label>
        <p className="m-0 text-xs text-muted">{t("Este computador envia na hora marcada. Se o Ponte estiver fechado, a mensagem sai assim que ele abrir.")}</p>
        {error && <p className="m-0 text-xs text-danger">{error}</p>}
        <div className="flex justify-end gap-2">
          <button type="button" className="rounded-lg px-3 py-1.5 text-sm hover:bg-surface-2" onClick={onClose}>
            {t("Cancelar")}
          </button>
          <button type="button" disabled={busy || !text.trim() || !Number.isFinite(due)} className="rounded-lg bg-accent px-4 py-1.5 text-sm font-medium text-on-accent disabled:opacity-50" onClick={save}>
            {t("Agendar")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Faixa na conversa com as mensagens agendadas dela (some quando não há nenhuma). */
export function ScheduledBar({ chat }: { chat: string }) {
  const [list, setList] = useState<ScheduledView[]>([]);
  const [open, setOpen] = useState(false);
  const [late, setLate] = useState(false);
  useEffect(() => {
    const load = () => void commands.scheduledList(chat).then(setList).catch(() => {});
    load();
    const a = events.scheduledChangedEvent.listen(load);
    const b = events.scheduledSentEvent.listen((e) => e.payload.chat === chat && e.payload.late && setLate(true));
    return () => {
      void a.then((f) => f());
      void b.then((f) => f());
    };
  }, [chat]);
  if (list.length === 0 && !late) return null;
  return (
    <div className="border-t border-border bg-surface px-4 py-1.5 text-xs">
      {late && (
        <p className="m-0 flex items-center justify-between gap-2 text-muted">
          {t("Uma mensagem agendada saiu com atraso (o Ponte estava fechado ou sem conexão na hora marcada).")}
          <button type="button" className="rounded px-1.5 hover:text-text" onClick={() => setLate(false)}>
            {t("Ok")}
          </button>
        </p>
      )}
      {list.length > 0 && (
        <button type="button" aria-expanded={open} className="rounded px-1 py-0.5 font-medium text-accent hover:bg-surface-2" onClick={() => setOpen((v) => !v)}>
          {list.length === 1 ? t("1 mensagem agendada") : t("{0} mensagens agendadas", { 0: list.length })}
        </button>
      )}
      {open && (
        <ul className="m-0 mt-1 flex max-h-48 list-none flex-col gap-1 overflow-y-auto p-0">
          {list.map((s) => (
            <li key={s.id} className="flex items-start gap-2 rounded-lg bg-surface-2 px-2.5 py-1.5">
              <span className="shrink-0 font-medium">{stamp(s.due_ms ?? 0)}</span>
              <span className="min-w-0 flex-1 truncate">{s.body}</span>
              <button type="button" className="shrink-0 rounded px-1.5 text-danger hover:bg-surface" onClick={() => void commands.cancelScheduled(s.id).catch(() => {})}>
                {t("Cancelar")}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
