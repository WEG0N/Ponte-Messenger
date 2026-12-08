// Seletor de emojis (C28): todos os emojis do padrão, por categoria, com busca (português e inglês), recentes e tom de
// pele, como no app oficial. Mostra só os que este computador sabe desenhar. Fecha com Esc ou clicando fora. Serve ao
// compositor (com figurinhas) e às reações.
import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { commands, type StickerView } from "../../lib/ipc/bindings";
import { recentEmojis } from "../../lib/emojis";
import { ALL_EMOJI_TEXT, canShow, EMOJI_CATEGORIES, loadEmojiFont, saveShown, saveTone, savedTone, searchEmojis, TONE_SAMPLES, withTone, type Tone } from "../../lib/emojiCatalog";
import { errorText, t } from "../../lib/i18n";
import { filterStickers, stickerCollections, type StickerCollection } from "../../lib/stickerFilter";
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
  const box = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const heads = useRef(new Map<string, HTMLElement>());
  // A fonte de emoji carrega em partes: o filtro "aparece neste PC" só vale com ela pronta.
  const [fontReady, setFontReady] = useState(false);
  useEffect(() => {
    let alive = true;
    void loadEmojiFont(ALL_EMOJI_TEXT).then(() => alive && setFontReady(true));
    return () => {
      alive = false;
    };
  }, []);
  // Todos os emojis numa rolagem só, com um título por categoria (os recentes primeiro), como no app oficial.
  const sections = useMemo(() => {
    const out: { id: string; label: string; icon: string; list: string[] }[] = [];
    if (!fontReady) return out;
    const recent = recentEmojis().filter(canShow);
    if (recent.length) out.push({ id: "recent", label: t("Recentes"), icon: "🕘", list: recent });
    for (const c of EMOJI_CATEGORIES) {
      const list = c.list.map(([e]) => withTone(e, tone)).filter(canShow);
      if (list.length) out.push({ id: c.id, label: c.label, icon: c.icon, list });
    }
    return out;
  }, [tone, fontReady]);
  useEffect(saveShown, [sections]);
  const [cat, setCat] = useState<string>(recentEmojis().length ? "recent" : "smileys");
  const jump = (id: string) => {
    setCat(id);
    const el = heads.current.get(id);
    if (el && scroller.current) scroller.current.scrollTo({ top: el.offsetTop, behavior: "smooth" });
  };
  // A aba acompanha a rolagem: fica marcada a última categoria que já chegou ao topo (medida pela seção, que não gruda
  // como o título).
  const onScroll = () => {
    const box = scroller.current;
    if (!box) return;
    let now = sections[0]?.id;
    for (const sec of sections) {
      const el = heads.current.get(sec.id);
      if (el && el.offsetTop <= box.scrollTop + 4) now = sec.id;
    }
    if (now && now !== cat) setCat(now);
  };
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
  const found = useMemo(
    () => (query.trim() && fontReady ? searchEmojis(query).map((e) => withTone(e, tone)).filter(canShow) : []),
    [query, tone, fontReady],
  );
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
          {sections.map((c) => (
            <button key={c.id} type="button" role="tab" aria-selected={cat === c.id} title={c.label} aria-label={c.label} className={`shrink-0 rounded-lg px-1 py-1 text-lg leading-none ${cat === c.id ? "bg-accent-soft" : "hover:bg-surface-2"}`} onClick={() => jump(c.id)}>
              {c.icon}
            </button>
          ))}
        </div>
      )}
      {query.trim() ? (
        <div className="grid max-h-72 grid-cols-9 gap-0.5 overflow-y-auto">
          {found.map((e) => (
            <button key={e} type="button" aria-label={e} className="rounded-lg py-1 text-xl leading-none hover:bg-surface-2" onClick={() => onPick(e)}>
              {e}
            </button>
          ))}
          {found.length === 0 && <p className="col-span-9 m-0 py-4 text-center text-xs text-muted">{t("Nenhum emoji encontrado.")}</p>}
        </div>
      ) : (
        <div ref={scroller} className="relative max-h-72 overflow-y-auto" onScroll={onScroll}>
          {sections.map((sec) => (
            <section key={sec.id} aria-label={sec.label} ref={(el) => void (el ? heads.current.set(sec.id, el) : heads.current.delete(sec.id))}>
              <h3
                className="sticky top-0 z-[1] m-0 bg-surface px-1 pb-1 pt-2 text-xs font-semibold text-muted"
              >
                {sec.label}
              </h3>
              <div className="grid grid-cols-9 gap-0.5 [content-visibility:auto] [contain-intrinsic-size:auto_200px]">
                {sec.list.map((e) => (
                  <button key={e} type="button" aria-label={e} className="rounded-lg py-1 text-xl leading-none hover:bg-surface-2" onClick={() => onPick(e)}>
                    {e}
                  </button>
                ))}
              </div>
            </section>
          ))}
        </div>
      )}
      </>
      )}
    </div>
  );
}

/**
 * Figurinhas (D10): favoritas primeiro, depois as recentes recebidas ou enviadas. A estrela marca favorita. Coleções e
 * busca por emoji (0.1.14): o pacote e os emojis vêm gravados na própria figurinha.
 */
function StickerGrid({ onPick }: { onPick: (s: StickerView) => void }) {
  const [list, setList] = useState<StickerView[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [collection, setCollection] = useState<StickerCollection>("");
  const [query, setQuery] = useState("");
  const load = () => void commands.listStickers().then(setList).catch((e: unknown) => setError(errorText(e)));
  useEffect(load, []);
  const packs = useMemo(() => stickerCollections(list ?? []), [list]);
  if (!list) return <p className="m-0 py-4 text-center text-xs text-muted">{error ?? t("Carregando…")}</p>;
  if (list.length === 0) return <p className="m-0 py-4 text-center text-xs text-muted">{t("As figurinhas que você receber aparecem aqui.")}</p>;
  const shown = filterStickers(list, collection, query, /\p{L}/u.test(query) ? searchEmojis(query, 40) : []);
  const chip = (id: StickerCollection, label: string) => (
    <button
      key={id || "all"}
      type="button"
      aria-pressed={collection === id}
      className={`shrink-0 rounded-full px-2.5 py-0.5 text-xs ${collection === id ? "bg-accent text-on-accent" : "bg-surface-2 text-muted hover:text-text"}`}
      onClick={() => setCollection(id)}
    >
      {label}
    </button>
  );
  return (
    <div className="flex flex-col gap-1.5">
      <input
        type="search"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder={t("Buscar por emoji ou coleção")}
        aria-label={t("Buscar figurinhas")}
        className="w-full rounded-lg bg-surface-2 px-2.5 py-1.5 text-sm outline-none focus:ring-2 focus:ring-accent"
      />
      <div className="flex gap-1 overflow-x-auto pb-0.5" role="group" aria-label={t("Coleções")}>
        {chip("", t("Todas"))}
        {list.some((s) => s.favorite) && chip("fav", t("Favoritas"))}
        {packs.map((p) => chip(p, p))}
      </div>
      <div className="grid max-h-64 grid-cols-4 gap-1 overflow-y-auto">
        {shown.map((s) => (
          <div key={s.sha} className="group relative">
            <button
              type="button"
              aria-label={s.emojis.length ? `${t("Enviar figurinha")} ${s.emojis.join(" ")}` : t("Enviar figurinha")}
              title={[s.pack, s.emojis.join(" ")].filter(Boolean).join(" · ") || undefined}
              className="block w-full rounded-lg p-1 hover:bg-surface-2"
              onClick={() => onPick(s)}
            >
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
        {shown.length === 0 && <p className="col-span-4 m-0 py-3 text-center text-xs text-muted">{t("Nenhuma figurinha encontrada.")}</p>}
        {error && <p className="col-span-4 m-0 text-xs text-danger">{error}</p>}
      </div>
    </div>
  );
}
