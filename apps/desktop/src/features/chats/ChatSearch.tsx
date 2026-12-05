// Busca dentro da conversa (C29) e "ir para uma data": barra sob o topo da conversa. A busca usa o índice de texto do
// núcleo só desta conversa (mais novas primeiro); Enter vai para a próxima mais antiga, Shift+Enter volta, Esc fecha.
// A data leva à primeira mensagem daquele dia (ou à seguinte, se o dia não teve mensagens).
import { useEffect, useRef, useState } from "react";
import { commands, type SearchHit } from "../../lib/ipc/bindings";
import { formatDayLabel, formatMessageTime } from "../../lib/format";
import { Icon } from "../../ui/Icon";
import { Snippet } from "./ChatList";
import { plural, t } from "../../lib/i18n";

/** Início do dia (hora local) de um valor de `<input type="date">` ("2026-03-15"); `null` se inválido. */
export function dayStart(value: string): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!m) return null;
  const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  return Number.isNaN(d.getTime()) ? null : d.getTime();
}

/** Hoje no formato do `<input type="date">`. */
function todayValue(now = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}`;
}

export function ChatSearch({
  jid,
  onJump,
  onDate,
  onClose,
}: {
  jid: string;
  /** Ir até uma mensagem encontrada. */
  onJump: (hit: SearchHit) => void;
  /** Ir até o primeiro momento de um dia (ms). */
  onDate: (ms: number) => void;
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [cur, setCur] = useState(-1);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);

  useEffect(() => {
    setCur(-1);
    const q = query.trim();
    if (q.length < 2) {
      setHits([]);
      return;
    }
    let alive = true;
    setBusy(true);
    const timer = window.setTimeout(() => {
      commands
        .searchMessages(q, jid)
        .then((h) => alive && setHits(h))
        .catch(() => alive && setHits([]))
        .finally(() => alive && setBusy(false));
    }, 250);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [query, jid]);

  /** `step` 1 = mais antiga (os resultados vêm das mais novas para as mais antigas); -1 = mais nova. */
  const go = (step: number) => {
    if (hits.length === 0) return;
    const next = cur < 0 ? 0 : (cur + step + hits.length) % hits.length;
    setCur(next);
    onJump(hits[next]!);
  };

  const status = query.trim().length < 2 ? "" : busy ? t("Buscando…") : hits.length === 0 ? t("Nada encontrado") : cur < 0 ? plural(hits.length, "{n} resultado", "{n} resultados") : t("{0} de {1}", { 0: cur + 1, 1: hits.length });

  return (
    <div className="relative shrink-0 border-b border-border bg-surface">
      <div className="flex items-center gap-2 px-4 py-2">
        <Icon name="search" size={17} className="shrink-0 text-muted" />
        <input
          ref={input}
          className="min-w-0 flex-1 rounded-lg bg-surface-2 px-3 py-1.5 text-sm outline-none focus:ring-2 focus:ring-accent"
          placeholder={t("Buscar nesta conversa")}
          aria-label={t("Buscar nesta conversa")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              go(e.shiftKey ? -1 : 1);
            } else if (e.key === "Escape") {
              e.preventDefault();
              onClose();
            }
          }}
        />
        <span className="w-24 shrink-0 text-right text-xs text-muted" aria-live="polite">
          {status}
        </span>
        <button type="button" className="flex h-8 w-8 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text disabled:opacity-40" aria-label={t("Resultado mais antigo")} title={t("Mais antigo (Enter)")} disabled={hits.length === 0} onClick={() => go(1)}>
          <Icon name="up" size={18} />
        </button>
        <button type="button" className="flex h-8 w-8 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text disabled:opacity-40" aria-label={t("Resultado mais novo")} title={t("Mais novo (Shift+Enter)")} disabled={hits.length === 0} onClick={() => go(-1)}>
          <Icon name="down" size={18} />
        </button>
        <label className="flex h-8 cursor-pointer items-center gap-1.5 rounded-full px-2 text-xs text-muted hover:bg-surface-2 hover:text-text" title={t("Ir para uma data")}>
          <Icon name="calendar" size={17} />
          <span className="sr-only">{t("Ir para uma data")}</span>
          <input
            type="date"
            className="w-[7.5rem] cursor-pointer bg-transparent text-xs text-text outline-none"
            max={todayValue()}
            aria-label={t("Ir para uma data")}
            onChange={(e) => {
              const ms = dayStart(e.target.value);
              if (ms != null) onDate(ms);
            }}
          />
        </label>
        <button type="button" className="flex h-8 w-8 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text" aria-label={t("Fechar a busca")} title={t("Fechar (Esc)")} onClick={onClose}>
          <Icon name="close" size={17} />
        </button>
      </div>
      {hits.length > 0 && (
        <ul className="m-0 max-h-56 list-none overflow-y-auto border-t border-border p-1" aria-label={t("Resultados")}>
          {hits.map((h, i) => (
            <li key={`${h.id}-${h.from_me}`}>
              <button
                type="button"
                className={`flex w-full items-baseline gap-3 rounded-lg px-3 py-1.5 text-left text-sm hover:bg-surface-2 ${i === cur ? "bg-accent-soft" : ""}`}
                onClick={() => {
                  setCur(i);
                  onJump(h);
                }}
              >
                <span className="w-28 shrink-0 text-xs text-muted">
                  {formatDayLabel(h.ts_ms)} {formatMessageTime(h.ts_ms)}
                </span>
                <span className="min-w-0 flex-1 truncate">
                  {h.from_me && <span className="text-muted">{t("Você")}: </span>}
                  <Snippet text={h.snippet} />
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
