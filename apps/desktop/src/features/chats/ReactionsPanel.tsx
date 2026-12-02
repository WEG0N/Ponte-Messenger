// Quem reagiu (como no app oficial, ao tocar nas reações de uma mensagem): todas ou por emoji, com o nome de cada
// pessoa. A reação desta conta vem primeiro e sai com um clique.
import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { commands, type ReactorView } from "../../lib/ipc/bindings";
import { errorText, plural, t } from "../../lib/i18n";
import { Avatar } from "./Avatar";

/** Posição fixa de um painel de `w`×`h` junto de `r`: embaixo se couber, senão em cima; sempre dentro da janela. */
export function placeNear(r: DOMRect, w: number, h: number, alignRight: boolean): CSSProperties {
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const below = r.bottom + 6;
  const top = below + h <= vh - 8 ? below : Math.max(8, r.top - h - 6);
  const left = Math.min(Math.max(8, alignRight ? r.right - w : r.left), Math.max(8, vw - w - 8));
  return { position: "fixed", top, left };
}

export function ReactionsPanel({
  chat,
  id,
  anchor,
  alignRight,
  version,
  onRemoveMine,
  onClose,
}: {
  chat: string;
  id: string;
  anchor: DOMRect;
  alignRight: boolean;
  /** Muda quando as reações da mensagem mudam: a lista é lida de novo. */
  version: string;
  onRemoveMine: () => void;
  onClose: () => void;
}) {
  const [list, setList] = useState<ReactorView[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<string>("all");
  const box = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    void commands
      .messageReactions(chat, id)
      .then((l) => {
        setList(l);
        if (l.length === 0) close.current();
      })
      .catch((e: unknown) => setError(errorText(e)));
  }, [chat, id, version]);
  useEffect(() => {
    const down = (e: MouseEvent) => box.current && !box.current.contains(e.target as Node) && close.current();
    const key = (e: KeyboardEvent) => e.key === "Escape" && (e.stopPropagation(), close.current());
    document.addEventListener("mousedown", down);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("mousedown", down);
      document.removeEventListener("keydown", key);
    };
  }, []);
  const counts = useMemo(() => {
    const m = new Map<string, number>();
    for (const r of list ?? []) m.set(r.emoji, (m.get(r.emoji) ?? 0) + 1);
    return [...m.entries()].sort((a, b) => b[1] - a[1]);
  }, [list]);
  const rows = (list ?? []).filter((r) => tab === "all" || r.emoji === tab);
  const tabClass = (on: boolean) =>
    `inline-flex shrink-0 items-center gap-1 rounded-full px-2.5 py-1 text-xs ${on ? "bg-accent-soft font-semibold text-accent" : "text-muted hover:bg-surface-2"}`;
  return createPortal(
    <div
      ref={box}
      data-popover
      role="dialog"
      aria-label={t("Reações")}
      className="z-50 flex w-72 max-w-[calc(100vw-1rem)] flex-col overflow-hidden rounded-xl border border-border bg-surface shadow-xl"
      style={placeNear(anchor, 288, 320, alignRight)}
    >
      <div className="flex gap-1 overflow-x-auto border-b border-border p-1.5" role="tablist" aria-label={t("Filtrar reações")}>
        <button type="button" role="tab" aria-selected={tab === "all"} className={tabClass(tab === "all")} onClick={() => setTab("all")}>
          {t("Todas")} <span>{list?.length ?? ""}</span>
        </button>
        {counts.map(([emoji, n]) => (
          <button key={emoji} type="button" role="tab" aria-selected={tab === emoji} aria-label={`${emoji} ${plural(n, "{n} reação", "{n} reações")}`} className={tabClass(tab === emoji)} onClick={() => setTab(emoji)}>
            <span className="text-sm leading-none">{emoji}</span> {n}
          </button>
        ))}
      </div>
      <ul className="m-0 max-h-64 list-none overflow-y-auto p-1">
        {!list && <li className="px-2 py-3 text-center text-xs text-muted">{error ?? t("Carregando…")}</li>}
        {rows.map((r) => {
          const inner = (
            <>
              <Avatar id={r.jid} name={r.name} size={32} />
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="truncate text-sm">{r.name}</span>
                {r.mine && <span className="text-xs text-muted">{t("Clique para remover")}</span>}
              </span>
              <span className="text-xl leading-none">{r.emoji}</span>
            </>
          );
          return (
            <li key={r.jid}>
              {r.mine ? (
                <button
                  type="button"
                  className="flex w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left hover:bg-surface-2"
                  onClick={() => {
                    onRemoveMine();
                    onClose();
                  }}
                >
                  {inner}
                </button>
              ) : (
                <div className="flex items-center gap-2.5 px-2 py-1.5">{inner}</div>
              )}
            </li>
          );
        })}
      </ul>
    </div>,
    document.body,
  );
}
