// Divisória "N mensagens não lidas" (rodada 0.1.12) e pedido de "pular até a mensagem" vindo de fora da conversa
// (busca global, favoritas). Sem IO: testado em rodada0112.test.ts.

/** A primeira não lida: contando de trás para frente as `n` recebidas mais novas. `null` se não estão carregadas. */
export function firstUnread(msgs: readonly { id: string; from_me: boolean; kind?: string }[], n: number): string | null {
  if (n <= 0) return null;
  let seen = 0;
  for (let i = msgs.length - 1; i >= 0; i--) {
    const m = msgs[i]!;
    if (m.from_me || m.kind === "system") continue;
    seen += 1;
    if (seen === n) return m.id;
  }
  return null;
}

/** Pedido de mostrar uma mensagem ao abrir a conversa (feito pela busca global ou pelas favoritas). */
export type PendingJump = { chat: string; id: string; ts: number | null };

let pending: PendingJump | null = null;

const jumpListeners = new Set<() => void>();

export function requestJump(j: PendingJump) {
  pending = j;
  for (const f of jumpListeners) f();
}

/** Avisa quando chega um pedido (a conversa já aberta também precisa pular). */
export function onJumpRequest(f: () => void): () => void {
  jumpListeners.add(f);
  return () => {
    jumpListeners.delete(f);
  };
}

/** O pedido para esta conversa, se houver (só uma vez). */
export function takeJump(chat: string): PendingJump | null {
  if (!pending || pending.chat !== chat) return null;
  const j = pending;
  pending = null;
  return j;
}

/** Texto colado grande demais para uma mensagem confortável: oferecer mandar como arquivo .txt. */
export const LONG_PASTE_CHARS = 3000;
export const LONG_PASTE_LINES = 60;

export function isLongPaste(text: string): boolean {
  if (text.length >= LONG_PASTE_CHARS) return true;
  let lines = 1;
  for (let i = 0; i < text.length; i++) if (text.charCodeAt(i) === 10 && ++lines >= LONG_PASTE_LINES) return true;
  return false;
}

/** Nome do arquivo .txt do texto colado: as primeiras palavras, sem caracteres que o Windows recusa. */
export function pasteFileName(text: string): string {
  const head = text
    .trim()
    .split(/\s+/)
    .slice(0, 5)
    .join(" ")
    .replace(/[\\/:*?"<>|\u0000-\u001f]/g, "")
    .slice(0, 40)
    .replace(/[. ]+$/, "")
    .trim();
  // Nomes reservados do Windows (CON, NUL, COM1…) viram outro.
  const safe = /^(con|prn|aux|nul|com\d|lpt\d)$/i.test(head) ? `texto ${head}` : head;
  return `${safe || "texto colado"}.txt`;
}
