// Seletor de emojis do compositor (C28): recentes, categorias e busca (português e inglês). Fecha com Esc ou clicando
// fora; o emoji entra na posição do cursor.
import { useEffect, useMemo, useRef, useState } from "react";
import { commands, type StickerView } from "../../lib/ipc/bindings";
import { EMOJI_CATEGORIES, recentEmojis, searchEmojis } from "../../lib/emojis";
import { errorText, t } from "../../lib/i18n";
import { Icon } from "../../ui/Icon";

export function EmojiPicker({
  onPick,
  onSticker,
  onCreateSticker,
  onClose,
}: {
  onPick: (e: string) => void;
  onSticker?: (s: StickerView) => void;
  /** Criar figurinha a partir de uma imagem (D11). */
  onCreateSticker?: () => void;
  onClose: () => void;
}) {
  const [mode, setMode] = useState<"emoji" | "sticker">("emoji");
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
    <div ref={box} role="dialog" aria-label={t("Emojis e figurinhas")} className="absolute bottom-14 left-2 z-30 flex w-80 flex-col gap-2 rounded-xl border border-border bg-surface p-2 shadow-xl">
      {onSticker && (
        <div className="flex gap-1 text-xs" role="tablist" aria-label={t("Emojis e figurinhas")}>
          {(["emoji", "sticker"] as const).map((m) => (
            <button key={m} type="button" role="tab" aria-selected={mode === m} className={`flex-1 rounded-lg px-2 py-1 ${mode === m ? "bg-accent-soft font-medium" : "hover:bg-surface-2"}`} onClick={() => setMode(m)}>
              {m === "emoji" ? t("Emojis") : t("Figurinhas")}
            </button>
          ))}
        </div>
      )}
      {mode === "sticker" && onCreateSticker && (
        <button type="button" className="mb-1 flex w-full items-center justify-center gap-1.5 rounded-lg py-1.5 text-xs font-medium text-accent hover:bg-surface-2" onClick={onCreateSticker}>
          <Icon name="plus" size={14} /> {t("Criar figurinha")}
        </button>
      )}
      {mode === "sticker" && onSticker ? <StickerGrid onPick={onSticker} /> : (
      <>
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
      </>
      )}
    </div>
  );
}

/** Figurinhas (D10): favoritas primeiro, depois as recentes recebidas ou enviadas. A estrela marca favorita. */
function StickerGrid({ onPick }: { onPick: (s: StickerView) => void }) {
  const [list, setList] = useState<StickerView[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = () => void commands.listStickers().then(setList).catch((e: unknown) => setError(errorText(e)));
  useEffect(load, []);
  if (!list) return <p className="m-0 py-4 text-center text-xs text-muted">{error ?? t("Carregando…")}</p>;
  if (list.length === 0) return <p className="m-0 py-4 text-center text-xs text-muted">{t("As figurinhas que você receber aparecem aqui.")}</p>;
  return (
    <div className="grid max-h-64 grid-cols-4 gap-1 overflow-y-auto">
      {list.map((s) => (
        <div key={s.sha} className="group relative">
          <button type="button" aria-label={t("Enviar figurinha")} className="block w-full rounded-lg p-1 hover:bg-surface-2" onClick={() => onPick(s)}>
            <img src={s.url} alt="" className="aspect-square w-full object-contain" />
          </button>
          <button
            type="button"
            aria-label={s.favorite ? t("Tirar das favoritas") : t("Favoritar figurinha")}
            aria-pressed={s.favorite}
            className={`absolute right-0.5 top-0.5 rounded-full bg-surface/80 px-1 text-xs ${s.favorite ? "text-warn" : "text-muted opacity-0 group-hover:opacity-100 focus:opacity-100"}`}
            onClick={() => void commands.favoriteSticker(s.sha, s.chat, s.id, !s.favorite).then(load).catch((e: unknown) => setError(errorText(e)))}
          >
            ★
          </button>
        </div>
      ))}
      {error && <p className="col-span-4 m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}
