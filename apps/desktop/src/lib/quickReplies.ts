// Respostas rápidas (C32, conta comercial): "/atalho" no começo da mensagem sugere o texto salvo.
import type { QuickReplyView } from "./ipc/bindings";

/** O que vem depois da barra, quando a mensagem é só "/algo" (sem espaço nem quebra de linha); senão, `null`. */
export function quickQuery(text: string): string | null {
  const m = /^\/(\S*)$/.exec(text);
  return m ? m[1]!.toLowerCase() : null;
}

/** Respostas cujo atalho (ou palavra-chave) começa com o digitado; no máximo 8. */
export function matchQuickReplies(items: QuickReplyView[], query: string): QuickReplyView[] {
  const q = query.toLowerCase();
  return items
    .filter((r) => r.shortcut.toLowerCase().startsWith(q) || (q !== "" && r.keywords.some((k) => k.toLowerCase().startsWith(q))))
    .slice(0, 8);
}

/** Cor da etiqueta comercial pelo índice que o celular manda (tons espaçados pelo ângulo de ouro). */
export function labelColor(index: number): string {
  const hue = Math.round((((index * 137.508) % 360) + 360) % 360);
  return `hsl(${hue} 62% 52%)`;
}
