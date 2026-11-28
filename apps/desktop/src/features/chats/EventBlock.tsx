// Evento (C18): a bolha com nome, quando, onde e quem vai, e os botões Vou / Talvez / Não vou; e a janela de criar.
import { useEffect, useState } from "react";
import { commands, events, type EventView } from "../../lib/ipc/bindings";
import { currentLang, errorText, plural, t } from "../../lib/i18n";
import { Icon } from "../../ui/Icon";

function when(start: number, end: number | null): string {
  const o: Intl.DateTimeFormatOptions = { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" };
  const s = new Date(start).toLocaleString(currentLang(), o);
  if (!end) return s;
  const sameDay = new Date(start).toDateString() === new Date(end).toDateString();
  const e = new Date(end).toLocaleString(currentLang(), sameDay ? { hour: "2-digit", minute: "2-digit" } : o);
  return `${s} – ${e}`;
}

const ANSWERS: { id: "going" | "maybe" | "not_going"; label: string }[] = [
  { id: "going", label: t("Vou") },
  { id: "maybe", label: t("Talvez") },
  { id: "not_going", label: t("Não vou") },
];

export function EventBlock({ chat, id, fallback, onError }: { chat: string; id: string; fallback: string | null; onError: (e: string) => void }) {
  const [ev, setEv] = useState<EventView | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    const load = () =>
      void commands
        .eventView(chat, id)
        .then((v) => setEv(v as EventView | null))
        .catch(() => {});
    load();
    const un = events.chatsChangedEvent.listen(() => load());
    return () => {
      void un.then((f) => f());
    };
  }, [chat, id]);

  if (!ev) {
    return (
      <div className="flex items-center gap-1.5">
        <Icon name="calendar" size={15} />
        <span>{fallback ?? t("Evento")}</span>
      </div>
    );
  }
  const answer = (r: string) => {
    setBusy(true);
    void commands
      .respondEvent(chat, id, r)
      .catch((e: unknown) => onError(errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="flex min-w-[240px] flex-col gap-1.5">
      <div className="flex items-start gap-2">
        <span className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-accent-soft text-accent">
          <Icon name="calendar" size={18} />
        </span>
        <div className="min-w-0">
          <div className={`font-semibold ${ev.canceled ? "line-through opacity-70" : ""}`}>{ev.name}</div>
          <div className="text-xs opacity-80">{(ev.start_ms ?? 0) > 0 ? when(ev.start_ms ?? 0, ev.end_ms ?? null) : t("Sem data")}</div>
          {ev.canceled && <div className="text-xs font-medium text-danger">{t("Evento cancelado")}</div>}
        </div>
      </div>
      {ev.description && <p className="m-0 whitespace-pre-wrap text-sm">{ev.description}</p>}
      {ev.location && (
        <div className="text-xs opacity-80">
          {t("Local:")} {ev.location}
        </div>
      )}
      {ev.join_link && (
        <div className="truncate text-xs">
          <span className="opacity-80">{t("Link:")}</span> {ev.join_link}
        </div>
      )}
      <div className="text-xs opacity-80">
        {ev.going.length > 0 ? plural(ev.going.length, "{n} vai", "{n} vão") : t("Ninguém confirmou ainda")}
        {ev.going.length > 0 && `: ${ev.going.slice(0, 5).join(", ")}${ev.going.length > 5 ? "…" : ""}`}
        {ev.maybe.length > 0 && ` · ${plural(ev.maybe.length, "{n} talvez", "{n} talvez")}`}
        {ev.not_going > 0 && ` · ${plural(ev.not_going, "{n} não vai", "{n} não vão")}`}
      </div>
      {!ev.canceled && (
        <div className="flex gap-1" role="group" aria-label={t("Responder ao evento")}>
          {ANSWERS.map((a) => (
            <button
              key={a.id}
              type="button"
              disabled={busy}
              aria-pressed={ev.mine === a.id}
              className={`flex-1 rounded-lg border px-2 py-1 text-xs font-medium disabled:opacity-50 ${ev.mine === a.id ? "border-accent bg-accent text-on-accent" : "border-current/20 hover:bg-black/5"}`}
              onClick={() => answer(a.id)}
            >
              {a.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/** "AAAA-MM-DDTHH:MM" local → ms. */
const toMs = (v: string) => (v ? new Date(v).getTime() : NaN);

export function EventDialog({ chat, onClose, onSent }: { chat: string; onClose: () => void; onSent: () => void }) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [start, setStart] = useState("");
  const [end, setEnd] = useState("");
  const [link, setLink] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, onClose]);

  const startMs = toMs(start);
  const endMs = toMs(end);
  const problem = !name.trim()
    ? t("Dê um nome ao evento.")
    : Number.isNaN(startMs)
      ? t("Escolha quando começa.")
      : !Number.isNaN(endMs) && endMs <= startMs
        ? t("O fim precisa ser depois do começo.")
        : null;

  function send() {
    if (problem) return setError(problem);
    setBusy(true);
    setError(null);
    void commands
      .sendEvent(chat, name.trim(), description.trim() || null, startMs, Number.isNaN(endMs) ? null : endMs, link.trim() || null)
      .then(onSent)
      .catch((e: unknown) => {
        setError(errorText(e));
        setBusy(false);
      });
  }

  const field = "rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent";
  return (
    <div role="dialog" aria-label={t("Criar evento")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl">
        <h2 className="m-0 text-lg font-semibold">{t("Criar evento")}</h2>
        <input autoFocus maxLength={100} placeholder={t("Nome do evento")} aria-label={t("Nome do evento")} className={field} value={name} onChange={(e) => setName(e.target.value)} />
        <textarea rows={2} maxLength={2048} placeholder={t("Descrição (opcional)")} className={`${field} resize-none`} value={description} onChange={(e) => setDescription(e.target.value)} />
        <label className="flex items-center justify-between gap-2">
          {t("Começa")}
          <input type="datetime-local" className={field} value={start} onChange={(e) => setStart(e.target.value)} />
        </label>
        <label className="flex items-center justify-between gap-2">
          {t("Termina (opcional)")}
          <input type="datetime-local" className={field} value={end} onChange={(e) => setEnd(e.target.value)} />
        </label>
        <input maxLength={500} placeholder={t("Link da chamada ou do lugar (opcional)")} aria-label={t("Link")} className={field} value={link} onChange={(e) => setLink(e.target.value)} />
        {error && <p className="m-0 text-danger">{error}</p>}
        <div className="flex justify-end gap-2">
          <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={onClose} disabled={busy}>
            {t("Cancelar")}
          </button>
          <button type="button" disabled={busy} className="rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50" onClick={send}>
            {t("Enviar")}
          </button>
        </div>
      </div>
    </div>
  );
}
