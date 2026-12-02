// Seletor de emojis (C28): todos os emojis do padrão, por categoria, com busca (português e inglês), recentes e tom de
// pele, como no app oficial. Mostra só os que este computador sabe desenhar. Fecha com Esc ou clicando fora. Serve ao
// compositor (com figurinhas) e às reações.
import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { commands, type StickerView } from "../../lib/ipc/bindings";
import { recentEmojis } from "../../lib/emojis";
import { canShow, EMOJI_CATEGORIES, saveTone, savedTone, searchEmojis, TONE_SAMPLES, withTone, type Tone } from "../../lib/emojiCatalog";
import { errorText, t } from "../../lib/i18n";
import { Icon } from "../../ui/Icon";

export function EmojiPicker({
  onPick,
  onSticker,
  onCreateSticker,
  onClose,
  className = "absolute bottom-14 left-2",
  style,
  label,
}: {
  onPick: (e: string) => void;
  onSticker?: (s: StickerView) => void;
  /** Criar figurinha a partir de uma imagem (D11). */
  onCreateSticker?: () => void;
  onClose: () => void;
  /** Onde fica (o padrão é sobre a caixa de mensagem). */
  className?: string;
  style?: CSSProperties;
  /** Nome do painel para leitores de tela. */
  label?: string;
}) {
  const [mode, setMode] = useState<"emoji" | "sticker">("emoji");
  const [query, setQuery] = useState("");
  const [tone, setTone] = useState<Tone>(savedTone());
  const [tones, setTones] = useState(false);
  const categories = useMemo(() => EMOJI_CATEGORIES.filter((c) => c.list.some(([e]) => canShow(e))), []);
  const [cat, setCat] = useState<string>(recentEmojis().length ? "recent" : "smileys");
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const down = (e: MouseEvent) => box.current && !box.current.contains(e.target as Node) && onClose();
    const key = (e: KeyboardEvent) => e.key === "Escape" && (e.stopPropagation(), onClose());
    document.addEventListener("mousedown", down);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("mousedown", down);
      document.removeEventListener("keydown", key);
    };
  }, [onClose]);
  const shown = useMemo(() => {
    const list = query.trim()
      ? searchEmojis(query)
      : cat === "recent"
        ? recentEmojis()
        : (EMOJI_CATEGORIES.find((c) => c.id === cat)?.list.map(([e]) => e) ?? []);
    return list.map((e) => (cat === "recent" && !query.trim() ? e : withTone(e, tone))).filter(canShow);
  }, [query, cat, tone]);
  const pickTone = (n: Tone) => {
    setTone(n);
    saveTone(n);
    setTones(false);
  };
  return (
    <div ref={box} role="dialog" aria-label={label ?? t("Emojis e figurinhas")} className={`${className} z-40 flex w-[22rem] max-w-[calc(100vw-1rem)] flex-col gap-2 rounded-xl border border-border bg-surface p-2 shadow-xl`} style={style}>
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
      <div className="relative flex gap-1.5">
        <input
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t("Buscar emoji")}
          aria-label={t("Buscar emoji")}
          className="min-w-0 flex-1 rounded-lg bg-surface-2 px-2 py-1.5 text-sm outline-none ring-accent focus:ring-2"
        />
        <button
          type="button"
          aria-label={t("Tom de pele")}
          title={t("Tom de pele")}
          aria-expanded={tones}
          className="rounded-lg px-1.5 text-lg leading-none hover:bg-surface-2"
          onClick={() => setTones((v) => !v)}
        >
          {TONE_SAMPLES[tone]}
        </button>
        {tones && (
          <div role="radiogroup" aria-label={t("Tom de pele")} className="absolute right-0 top-full z-10 mt-1 flex gap-0.5 rounded-full border border-border bg-surface p-1 shadow-lg">
            {TONE_SAMPLES.map((sample, n) => (
              <button
                key={sample}
                type="button"
                role="radio"
                aria-checked={tone === n}
                aria-label={n === 0 ? t("Sem tom") : t("Tom {0}", { 0: n })}
                className={`flex h-8 w-8 items-center justify-center rounded-full text-lg ${tone === n ? "bg-accent-soft" : "hover:bg-surface-2"}`}
                onClick={() => pickTone(n as Tone)}
              >
                {sample}
              </button>
            ))}
          </div>
        )}
      </div>
      {!query.trim() && (
        <div className="flex justify-between gap-0.5 overflow-x-auto [scrollbar-width:none]" role="tablist" aria-label={t("Categorias de emoji")}>
          <button type="button" role="tab" aria-selected={cat === "recent"} title={t("Recentes")} aria-label={t("Recentes")} className={`shrink-0 rounded-lg px-1 py-1 text-lg leading-none ${cat === "recent" ? "bg-accent-soft" : "hover:bg-surface-2"}`} onClick={() => setCat("recent")}>
            🕘
          </button>
          {categories.map((c) => (
            <button key={c.id} type="button" role="tab" aria-selected={cat === c.id} title={c.label} aria-label={c.label} className={`shrink-0 rounded-lg px-1 py-1 text-lg leading-none ${cat === c.id ? "bg-accent-soft" : "hover:bg-surface-2"}`} onClick={() => setCat(c.id)}>
              {c.icon}
            </button>
          ))}
        </div>
      )}
      <div className="grid max-h-64 grid-cols-9 gap-0.5 overflow-y-auto">
        {shown.map((e) => (
          <button key={e} type="button" aria-label={e} className="rounded-lg py-1 text-xl leading-none hover:bg-surface-2" onClick={() => onPick(e)}>
            {e}
          </button>
        ))}
        {shown.length === 0 && <p className="col-span-9 m-0 py-4 text-center text-xs text-muted">{query.trim() ? t("Nenhum emoji encontrado.") : t("Os emojis que você usar aparecem aqui.")}</p>}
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
