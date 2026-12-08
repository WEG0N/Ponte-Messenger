// Barra de formatação (0.1.14): aplica (ou tira) a marcação do WhatsApp no trecho selecionado do campo de texto.
// Pares em volta do trecho: *negrito*, _itálico_, ~tachado~, `código` e ```monoespaçado```; no começo de cada
// linha: "- " (lista), "1. " (numerada) e "> " (citação). Sem IO: testado em formatBar.test.ts.

export type FormatKind = "bold" | "italic" | "strike" | "code" | "mono" | "list" | "numbered" | "quote";
export type Edit = { text: string; start: number; end: number };

const WRAP: Partial<Record<FormatKind, string>> = { bold: "*", italic: "_", strike: "~", code: "`", mono: "```" };

/** Aplica o formato à seleção [start, end). Se o trecho já está marcado, tira a marcação. */
export function applyFormat(text: string, start: number, end: number, kind: FormatKind): Edit {
  const mark = WRAP[kind];
  if (mark) {
    // Espaços nas pontas ficam de fora (o WhatsApp não reconhece "* negrito *").
    let s = start;
    let e = end;
    while (s < e && /\s/.test(text[s]!)) s++;
    while (e > s && /\s/.test(text[e - 1]!)) e--;
    const inner = text.slice(s, e);
    const n = mark.length;
    if (text.slice(s - n, s) === mark && text.slice(e, e + n) === mark) {
      return { text: text.slice(0, s - n) + inner + text.slice(e + n), start: s - n, end: e - n };
    }
    if (inner.length > 2 * n && inner.startsWith(mark) && inner.endsWith(mark)) {
      const bare = inner.slice(n, -n);
      return { text: text.slice(0, s) + bare + text.slice(e), start: s, end: s + bare.length };
    }
    if (!inner) return { text: text.slice(0, s) + mark + mark + text.slice(s), start: s + n, end: s + n };
    return { text: text.slice(0, s) + mark + inner + mark + text.slice(e), start: s + n, end: e + n };
  }
  // Linhas inteiras tocadas pela seleção.
  const lineStart = text.lastIndexOf("\n", start - 1) + 1;
  const nl = text.indexOf("\n", end > start && text[end - 1] === "\n" ? end - 1 : end);
  const lineEnd = nl < 0 ? text.length : nl;
  const lines = text.slice(lineStart, lineEnd).split("\n");
  const prefix = (i: number) => (kind === "list" ? "- " : kind === "numbered" ? `${i + 1}. ` : "> ");
  const has = (l: string) => (kind === "list" ? /^[-*•] /.test(l) : kind === "numbered" ? /^\d+\. /.test(l) : /^> /.test(l));
  const all = lines.every((l) => !l.trim() || has(l));
  let n = 0;
  const out = lines.map((l) => {
    if (!l.trim()) return l;
    if (all) return l.replace(kind === "numbered" ? /^\d+\. / : kind === "list" ? /^[-*•] / : /^> /, "");
    return prefix(n++) + l;
  });
  const block = out.join("\n");
  return { text: text.slice(0, lineStart) + block + text.slice(lineEnd), start: lineStart, end: lineStart + block.length };
}

/** Atalhos de teclado do app oficial: Ctrl+B, Ctrl+I e Ctrl+Shift+X (tachado). Ctrl+Shift+M já silencia a conversa. */
export function formatForKey(e: { key: string; ctrlKey: boolean; shiftKey: boolean; altKey: boolean }): FormatKind | null {
  if (!e.ctrlKey || e.altKey) return null;
  const k = e.key.toLowerCase();
  if (!e.shiftKey && k === "b") return "bold";
  if (!e.shiftKey && k === "i") return "italic";
  if (e.shiftKey && k === "x") return "strike";
  return null;
}
