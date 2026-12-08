// Galeria (D15): o primeiro link de uma mensagem. Sem IO (testado em gallery.test.ts).

/** Que prévia um documento tem no painel: a 1ª página (PDF), a própria imagem, ou nenhuma. */
export function docPreviewKind(name: string | null | undefined): "pdf" | "image" | null {
  const ext = (name ?? "").toLowerCase().split(".").pop() ?? "";
  if (ext === "pdf") return "pdf";
  if (["jpg", "jpeg", "png", "webp", "gif", "bmp"].includes(ext)) return "image";
  return null;
}

/** O primeiro endereço http(s) ou www do texto, já com https:// no começo quando faltar. */
export function firstLink(text: string): string | null {
  const m = /\b((?:https?:\/\/|www\.)[^\s<>"']+)/i.exec(text);
  if (!m?.[1]) return null;
  const url = m[1].replace(/[.,;:!?)\]]+$/, "");
  return /^https?:\/\//i.test(url) ? url : `https://${url}`;
}
