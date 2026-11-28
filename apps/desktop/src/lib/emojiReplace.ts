// Trocar texto por emoji ao digitar (configuração): ":)" seguido de espaço vira 🙂, como no app oficial. Sem IO
// (testado em emojiReplace.test.ts).

export const EMOJI_SHORTCUTS: Record<string, string> = {
  ":)": "🙂",
  ":-)": "🙂",
  ":D": "😃",
  ":-D": "😃",
  ";)": "😉",
  ";-)": "😉",
  ":(": "🙁",
  ":-(": "🙁",
  ":P": "😛",
  ":-P": "😛",
  ":p": "😛",
  ":O": "😮",
  ":o": "😮",
  ":'(": "😢",
  ":|": "😐",
  "<3": "❤️",
  "</3": "💔",
  "xD": "😆",
  "XD": "😆",
  ":*": "😘",
};

/**
 * Depois de um espaço ou quebra de linha digitado em `caret`, troca o atalho logo antes dele (sozinho, sem letra
 * colada à esquerda). Devolve o texto e o cursor novos, ou `null` se não há o que trocar.
 */
export function replaceEmojiShortcut(text: string, caret: number): { text: string; caret: number } | null {
  const typed = text[caret - 1];
  if (typed !== " " && typed !== "\n") return null;
  const before = text.slice(0, caret - 1);
  for (const [k, v] of Object.entries(EMOJI_SHORTCUTS)) {
    if (!before.endsWith(k)) continue;
    const start = before.length - k.length;
    const prev = start > 0 ? before[start - 1]! : "";
    if (prev && !/\s/.test(prev)) continue;
    const next = before.slice(0, start) + v + text.slice(caret - 1);
    return { text: next, caret: caret - k.length + v.length };
  }
  return null;
}
