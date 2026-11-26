// Galeria (D15): o primeiro link de uma mensagem. Sem IO (testado em gallery.test.ts).

/** O primeiro endereço http(s) ou www do texto, já com https:// no começo quando faltar. */
export function firstLink(text: string): string | null {
  const m = /\b((?:https?:\/\/|www\.)[^\s<>"']+)/i.exec(text);
  if (!m?.[1]) return null;
  const url = m[1].replace(/[.,;:!?)\]]+$/, "");
  return /^https?:\/\//i.test(url) ? url : `https://${url}`;
}
