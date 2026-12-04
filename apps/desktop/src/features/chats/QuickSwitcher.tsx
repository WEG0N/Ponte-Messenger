// Troca rápida de conversa (Ctrl+K): digite parte do nome (ou do número) e Enter abre a conversa, sem usar o mouse.
// Setas escolhem; Esc fecha. Sem nada digitado, mostra as conversas mais recentes.
import { useEffect, useRef, useState } from "react";
import { commands, type ChatSummary } from "../../lib/ipc/bindings";
import { t } from "../../lib/i18n";
import { Avatar } from "./Avatar";

export function QuickSwitcher({ onPick, onClose }: { onPick: (jid: string) => void; onClose: () => void }) {
  const [query, setQuery] = useState("");
  const [list, setList] = useState<ChatSummary[]>([]);
  const [pick, setPick] = useState(0);
  const listRef = useRef<HTMLUListElement>(null);
  useEffect(() => {
    let alive = true;
    const q = query.trim();
    const timer = window.setTimeout(
      () =>
        void commands
          .listChats("all", q || null, 8, null)
          .then((r) => {
            if (!alive) return;
            setList(r.chats as ChatSummary[]);
            setPick(0);
          })
          .catch(() => {}),
      q ? 80 : 0,
    );
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [query]);
  useEffect(() => {
    listRef.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  }, [pick]);
  const choose = (c: ChatSummary | undefined) => {
    if (!c) return;
    onClose();
    onPick(c.jid);
  };
  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center bg-black/30 pt-[12vh]" onMouseDown={onClose}>
      <div
        role="dialog"
        aria-label={t("Ir para uma conversa")}
        className="flex w-[30rem] max-w-[calc(100vw-2rem)] flex-col overflow-hidden rounded-2xl border border-border bg-surface shadow-2xl"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <input
          autoFocus
          value={query}
          placeholder={t("Ir para uma conversa…")}
          aria-label={t("Ir para uma conversa")}
          className="border-b border-border bg-transparent px-4 py-3 text-base outline-none"
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              onClose();
            } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              const d = e.key === "ArrowDown" ? 1 : -1;
              setPick((p) => (list.length ? (p + d + list.length) % list.length : 0));
            } else if (e.key === "Enter") {
              e.preventDefault();
              choose(list[pick]);
            }
          }}
        />
        <ul ref={listRef} role="listbox" aria-label={t("Conversas")} className="m-0 max-h-80 list-none overflow-y-auto p-1">
          {list.map((c, i) => (
            <li key={c.jid}>
              <button
                type="button"
                role="option"
                aria-selected={i === pick}
                className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left ${i === pick ? "bg-accent-soft" : "hover:bg-surface-2"}`}
                onMouseEnter={() => setPick(i)}
                onClick={() => choose(c)}
              >
                <Avatar id={c.jid} name={c.title} size={32} group={c.kind === "group"} />
                <span className="min-w-0 flex-1 truncate text-sm">{c.title}</span>
                {c.unread > 0 && <span className="rounded-full bg-accent px-1.5 text-xs font-semibold text-on-accent">{c.unread}</span>}
              </button>
            </li>
          ))}
          {list.length === 0 && <li className="px-3 py-4 text-center text-sm text-muted">{t("Nenhuma conversa encontrada.")}</li>}
        </ul>
        <p className="m-0 border-t border-border px-4 py-2 text-xs text-muted">{t("Enter abre · ↑↓ escolhem · Esc fecha")}</p>
      </div>
    </div>
  );
}
