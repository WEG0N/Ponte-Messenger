// Catálogo completo de emojis (C28), como no app oficial: todos os do padrão Unicode, nas categorias e na ordem do
// Unicode, com busca em português e inglês e tons de pele. Gerado por tools/emojis.cjs a partir do emojibase-data e
// carregado só junto com o seletor (testado em emojiCatalog.test.ts).
import data from "../generated/emojis.json";
import { checkEmojiFont, emojiFontWorks } from "./emojiFont";
import { fold } from "./emojis";
import { t } from "./i18n";

/** Emoji, palavras de busca (sem acento) e, se houver, as 5 variações de tom de pele (clara → escura). */
type Entry = [string, string, string[]?];

const LABELS: Record<string, [string, string]> = {
  smileys: [t("Rostos"), "😀"],
  people: [t("Pessoas e gestos"), "👍"],
  nature: [t("Animais e natureza"), "🐶"],
  food: [t("Comida e bebida"), "🍕"],
  travel: [t("Viagens e lugares"), "✈️"],
  activities: [t("Atividades"), "⚽"],
  objects: [t("Objetos"), "💡"],
  symbols: [t("Símbolos"), "❤️"],
  flags: [t("Bandeiras"), "🏁"],
};

export const EMOJI_CATEGORIES = (data as [string, Entry[]][]).map(([id, list]) => ({
  id,
  label: LABELS[id]?.[0] ?? id,
  icon: LABELS[id]?.[1] ?? list[0]?.[0] ?? "",
  list,
}));

const ALL: Entry[] = EMOJI_CATEGORIES.flatMap((c) => c.list);
/** Todos os emojis e variações de tom num texto só, para carregar as partes da fonte de uma vez. */
export const ALL_EMOJI_TEXT = ALL.map((e) => [e[0], ...(e[2] ?? [])].join("")).join("");
const SKINS = new Map(ALL.filter((e) => e[2]).map((e) => [e[0], e[2]!]));

/** Tom de pele: 0 = o amarelo padrão; 1 (clara) a 5 (escura). */
export type Tone = 0 | 1 | 2 | 3 | 4 | 5;
export const TONE_SAMPLES = ["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"] as const;

/** O emoji no tom escolhido, quando ele tem variações; senão, como é. */
export function withTone(e: string, tone: Tone): string {
  return tone ? (SKINS.get(e)?.[tone - 1] ?? e) : e;
}

const TONE_KEY = "ponte.emojiTom";
export function savedTone(): Tone {
  try {
    const n = Number(localStorage.getItem(TONE_KEY));
    return (n >= 0 && n <= 5 ? n : 0) as Tone;
  } catch {
    return 0;
  }
}
export function saveTone(tone: Tone) {
  try {
    localStorage.setItem(TONE_KEY, String(tone));
  } catch {
    /* sem armazenamento: só não lembra */
  }
}

/**
 * Emojis cujas palavras começam com cada termo buscado. Primeiro os que têm a palavra exata e os que a trazem no nome
 * (as primeiras palavras), depois os demais na ordem do Unicode.
 */
export function searchEmojis(query: string, limit = 80): string[] {
  const terms = fold(query).split(/\s+/).filter(Boolean);
  if (terms.length === 0) return [];
  const scored: { e: string; score: number; i: number }[] = [];
  ALL.forEach(([e, words], i) => {
    const w = words.split(" ");
    let score = 0;
    for (const q of terms) {
      const at = w.findIndex((x) => x.startsWith(q));
      if (at < 0) return;
      if (w[at] === q) score += 2;
      // O nome do emoji vem primeiro nas palavras: casar com ele vale mais.
      score += at === 0 ? 2 : at < 3 ? 1 : 0;
    }
    scored.push({ e, score, i });
  });
  return scored
    .sort((a, b) => b.score - a.score || a.i - b.i)
    .slice(0, limit)
    .map((x) => x.e);
}

// O Ponte traz a própria fonte de emoji (Noto Color Emoji, em emoji-font.css), com todos os emojis e as bandeiras,
// quando ela desenha neste computador (emojiFont.ts); se não, fica a do Windows, que não tem bandeiras e, no Windows 10,
// só tem os emojis até mais ou menos 2019. E o catálogo do Unicode pode trazer emojis mais novos que a fonte. Este teste
// desenha o emoji num canvas com tinta vermelha: emoji colorido ignora a tinta; o que vira letra ou quadradinho sai
// vermelho. Sequências que a fonte não junta (família, profissões) saem largas, com um desenho por pessoa. Só vale
// depois de loadEmojiFont: a fonte carrega em partes, sob demanda.
const shown = new Map<string, boolean>();
let pen: CanvasRenderingContext2D | null | undefined;
let unit = 0;

// O resultado fica guardado por computador (muda com a fonte, o Windows ou o navegador embutido): abrir de novo é
// instantâneo. A v2 foi guardada com a fonte própria invisível em alguns Windows 10 (tudo "não aparece"): descartada.
const SHOWN_KEY = "ponte.emojiDesenha.v3";
let dirty = false;
let restored = false;

/** Lê o resultado guardado, se for do mesmo navegador e da mesma fonte (chamado depois do teste da fonte). */
function restore() {
  if (restored) return;
  restored = true;
  try {
    localStorage.removeItem("ponte.emojiDesenha.v2");
    const saved = JSON.parse(localStorage.getItem(SHOWN_KEY) ?? "null") as { ua?: string; noto?: boolean; yes?: string[]; no?: string[] } | null;
    if (saved && saved.ua === globalThis.navigator?.userAgent && saved.noto === emojiFontWorks()) {
      for (const e of saved.yes ?? []) shown.set(e, true);
      for (const e of saved.no ?? []) shown.set(e, false);
    }
  } catch {
    /* sem armazenamento: testa de novo */
  }
}

/** Guarda o que já foi testado (chamado depois de montar o seletor). */
export function saveShown() {
  if (!dirty) return;
  dirty = false;
  try {
    const yes: string[] = [];
    const no: string[] = [];
    for (const [e, ok] of shown) (ok ? yes : no).push(e);
    localStorage.setItem(SHOWN_KEY, JSON.stringify({ ua: globalThis.navigator?.userAgent, noto: emojiFontWorks(), yes, no }));
  } catch {
    /* sem armazenamento: só não guarda */
  }
}

function canvas(): CanvasRenderingContext2D | null {
  if (pen !== undefined) return pen;
  // O jsdom dos testes não tem canvas (e reclama no console ao tentar): considera que tudo aparece.
  if (/jsdom/i.test(globalThis.navigator?.userAgent ?? "")) return (pen = null);
  try {
    const c = document.createElement("canvas");
    c.width = c.height = 40;
    pen = c.getContext("2d", { willReadFrequently: true }) ?? null;
    if (pen) {
      pen.font = emojiFontWorks() ? "32px 'Noto Color Emoji', 'Segoe UI Emoji', sans-serif" : "32px 'Segoe UI Emoji', sans-serif";
      pen.textBaseline = "top";
      unit = pen.measureText("😀").width;
    }
  } catch {
    pen = null;
  }
  return pen;
}

/**
 * Carrega as partes da fonte de emoji que cobrem `text` (ela vem em partes, sob demanda), se ela desenha neste
 * computador. O teste do canvas só vale com a fonte já carregada; sem isso, mediria com a do Windows.
 */
export async function loadEmojiFont(text: string): Promise<void> {
  if (!(await checkEmojiFont())) return;
  try {
    await document.fonts.load("32px 'Noto Color Emoji'", text);
  } catch {
    /* sem a API de fontes (testes): segue com o que houver */
  }
}

/** O emoji aparece certo neste computador. Sem canvas (testes), considera que sim. */
export function canShow(e: string): boolean {
  restore();
  const known = shown.get(e);
  if (known !== undefined) return known;
  const ctx = canvas();
  if (!ctx || !unit) return true;
  let ok = ctx.measureText(e).width < unit * 1.5;
  if (ok) {
    ctx.clearRect(0, 0, 40, 40);
    ctx.fillStyle = "#ff0000";
    ctx.fillText(e, 0, 0);
    const px = ctx.getImageData(0, 0, 40, 40).data;
    ok = false;
    for (let i = 0; i < px.length; i += 4) {
      if (px[i + 3]! > 0 && !(px[i]! > 200 && px[i + 1]! < 60 && px[i + 2]! < 60)) {
        ok = true;
        break;
      }
    }
  }
  shown.set(e, ok);
  dirty = true;
  return ok;
}
