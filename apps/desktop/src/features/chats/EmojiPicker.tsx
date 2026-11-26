// Seletor de emojis do compositor (C28): recentes, categorias e busca (português e inglês). Fecha com Esc ou clicando
// fora; o emoji entra na posição do cursor.
import { useEffect, useMemo, useRef, useState } from "react";
import { EMOJI_CATEGORIES, recentEmojis, searchEmojis } from "../../lib/emojis";
import { t } from "../../lib/i18n";

export function EmojiPicker({ onPick, onClose }: { onPick: (e: string) => void; onClose: () => void }) {
  const [query, setQuery] = useState("");
  const [cat, setCat] = useState<string>(recentEmojis().length ? "recent" : "smileys");
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const down = (e: MouseEvent) => box.current && !box.current.contains(e.target as Node) && onClose();
    const key = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("mousedown", down);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("mousedown", down);
      document.removeEventListener("keydown", key);
    };
  }, [onClose]);
  const shown = useMemo(() => {
    if (query.trim()) return searchEmojis(query);
    if (cat === "recent") return recentEmojis();
    return EMOJI_CATEGORIES.find((c) => c.id === cat)?.list.map(([e]) => e) ?? [];
  }, [query, cat]);
  return (
    <div ref={box} role="dialog" aria-label={t("Emojis")} className="absolute bottom-14 left-2 z-30 flex w-80 flex-col gap-2 rounded-xl border border-border bg-surface p-2 shadow-xl">
      <input
        autoFocus
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder={t("Buscar emoji")}
        aria-label={t("Buscar emoji")}
        className="rounded-lg bg-surface-2 px-2 py-1.5 text-sm outline-none ring-accent focus:ring-2"
      />
      {!query.trim() && (
        <div className="flex gap-1" role="tablist" aria-label={t("Categorias de emoji")}>
          <button type="button" role="tab" aria-selected={cat === "recent"} title={t("Recentes")} aria-label={t("Recentes")} className={`rounded-lg px-2 py-1 text-xs ${cat === "recent" ? "bg-accent-soft" : "hover:bg-surface-2"}`} onClick={() => setCat("recent")}>
            {t("Recentes")}
          </button>
          {EMOJI_CATEGORIES.map((c) => (
            <button key={c.id} type="button" role="tab" aria-selected={cat === c.id} title={c.label} aria-label={c.label} className={`rounded-lg px-1.5 py-1 text-lg leading-none ${cat === c.id ? "bg-accent-soft" : "hover:bg-surface-2"}`} onClick={() => setCat(c.id)}>
              {c.icon}
            </button>
          ))}
        </div>
      )}
      <div className="grid max-h-56 grid-cols-8 gap-0.5 overflow-y-auto">
        {shown.map((e) => (
          <button key={e} type="button" aria-label={e} className="rounded-lg py-1 text-xl leading-none hover:bg-surface-2" onClick={() => onPick(e)}>
            {e}
          </button>
        ))}
        {shown.length === 0 && <p className="col-span-8 m-0 py-4 text-center text-xs text-muted">{query.trim() ? t("Nenhum emoji encontrado.") : t("Os emojis que você usar aparecem aqui.")}</p>}
      </div>
    </div>
  );
}
