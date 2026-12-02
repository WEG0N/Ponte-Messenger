// Emojis (C28): o que o compositor usa a toda hora (acentos na busca, recentes e inserir no cursor). O catálogo
// completo fica em emojiCatalog.ts, carregado só com o seletor. Recentes ficam neste computador.

/** Tira acentos e caixa, para buscar "coração" com "coracao". */
export function fold(s: string): string {
  return s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

const RECENT_KEY = "ponte.emojiRecentes";
const RECENT_MAX = 24;

export function recentEmojis(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string").slice(0, RECENT_MAX) : [];
  } catch {
    return [];
  }
}

/** Põe o emoji no começo dos recentes (sem repetir). */
export function rememberEmoji(e: string): string[] {
  const next = [e, ...recentEmojis().filter((x) => x !== e)].slice(0, RECENT_MAX);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(next));
  } catch {
    /* sem armazenamento: só não lembra */
  }
  return next;
}

/** Insere `e` no texto na posição do cursor; devolve o texto novo e o cursor depois do emoji. */
export function insertAt(text: string, caret: number, e: string): { text: string; caret: number } {
  const at = Math.max(0, Math.min(caret, text.length));
  return { text: text.slice(0, at) + e + text.slice(at), caret: at + e.length };
}
