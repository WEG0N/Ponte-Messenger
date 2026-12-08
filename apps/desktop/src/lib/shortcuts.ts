// Atalhos de teclado (L08): a lista que a interface mostra e a regra que transforma uma tecla em ação. Sem IO
// (testado em shortcuts.test.ts). Seguem os atalhos do WhatsApp para Windows onde eles existem; os demais são do
// Ponte. A conferência contra o app oficial fica para a Fase 15.
import { t } from "./i18n";

export type Action =
  | "pane-chats"
  | "pane-status"
  | "pane-calls"
  | "pane-communities"
  | "pane-contacts"
  | "settings"
  | "search"
  | "new-chat"
  | "next-chat"
  | "prev-chat"
  | "archive"
  | "mark-unread"
  | "mute"
  | "pin"
  | "close-chat"
  | "zoom-in"
  | "zoom-out"
  | "zoom-reset"
  | "lock"
  | "quick-switch"
  | "discreet"
  | "presentation"
  | "help";

export type KeyLike = { key: string; ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey?: boolean };

type Def = { action: Action; keys: string; label: string; match: (e: KeyLike) => boolean };

const ctrl = (k: string, shift = false) => (e: KeyLike) =>
  e.ctrlKey && !e.altKey && e.shiftKey === shift && e.key.toLowerCase() === k.toLowerCase();

export const SHORTCUTS: Def[] = [
  { action: "quick-switch", keys: "Ctrl+K", label: t("Ir para uma conversa"), match: ctrl("k") },
  { action: "search", keys: "Ctrl+F", label: t("Pesquisar conversas"), match: ctrl("f") },
  { action: "new-chat", keys: "Ctrl+N", label: t("Nova conversa"), match: ctrl("n") },
  { action: "next-chat", keys: "Ctrl+Tab", label: t("Próxima conversa"), match: (e) => e.ctrlKey && !e.shiftKey && e.key === "Tab" },
  { action: "prev-chat", keys: "Ctrl+Shift+Tab", label: t("Conversa anterior"), match: (e) => e.ctrlKey && e.shiftKey && e.key === "Tab" },
  { action: "archive", keys: "Ctrl+E", label: t("Arquivar ou desarquivar a conversa"), match: ctrl("e") },
  { action: "mark-unread", keys: "Ctrl+Shift+U", label: t("Marcar como não lida ou lida"), match: ctrl("u", true) },
  { action: "mute", keys: "Ctrl+Shift+M", label: t("Silenciar ou reativar a conversa"), match: ctrl("m", true) },
  { action: "pin", keys: "Ctrl+Shift+P", label: t("Fixar ou desafixar a conversa"), match: ctrl("p", true) },
  { action: "close-chat", keys: "Ctrl+W", label: t("Fechar a conversa"), match: ctrl("w") },
  { action: "pane-chats", keys: "Ctrl+1", label: t("Conversas"), match: ctrl("1") },
  { action: "pane-status", keys: "Ctrl+2", label: t("Status"), match: ctrl("2") },
  { action: "pane-calls", keys: "Ctrl+3", label: t("Chamadas"), match: ctrl("3") },
  { action: "pane-communities", keys: "Ctrl+4", label: t("Comunidades"), match: ctrl("4") },
  { action: "pane-contacts", keys: "Ctrl+5", label: t("Contatos"), match: ctrl("5") },
  { action: "settings", keys: "Ctrl+,", label: t("Configurações"), match: ctrl(",") },
  { action: "zoom-in", keys: "Ctrl+=", label: t("Aumentar a interface"), match: (e) => e.ctrlKey && !e.altKey && (e.key === "=" || e.key === "+") },
  { action: "zoom-out", keys: "Ctrl+-", label: t("Diminuir a interface"), match: (e) => e.ctrlKey && !e.altKey && e.key === "-" },
  { action: "zoom-reset", keys: "Ctrl+0", label: t("Tamanho normal"), match: ctrl("0") },
  { action: "lock", keys: "Ctrl+L", label: t("Bloquear o app (com o bloqueio ligado)"), match: ctrl("l") },
  { action: "discreet", keys: "Ctrl+Shift+D", label: t("Ligar ou desligar o modo discreto"), match: ctrl("d", true) },
  { action: "presentation", keys: "Ctrl+Shift+A", label: t("Ligar ou desligar o modo apresentação"), match: ctrl("a", true) },
  { action: "help", keys: "Ctrl+/", label: t("Ver os atalhos"), match: (e) => e.ctrlKey && (e.key === "/" || e.key === ";") },
];

/** A ação da tecla, se houver. */
export function actionFor(e: KeyLike): Action | null {
  if (e.metaKey) return null;
  return SHORTCUTS.find((s) => s.match(e))?.action ?? null;
}

/** As conversas como a lista mostra agora (a lista atualiza; os atalhos de próxima/anterior e de ação leem). */
type ListedChat = { jid: string; archived: boolean; pinned: boolean; unread: number; marked_unread: boolean; muted_until_ms: number | null };
let listed: ListedChat[] = [];
export function setListedChats(chats: ListedChat[]) {
  listed = chats;
}
export function chatOrder(): string[] {
  return listed.map((c) => c.jid);
}
export function listedChat(jid: string): ListedChat | undefined {
  return listed.find((c) => c.jid === jid);
}

/** A conversa vizinha na lista (dá a volta nas pontas); sem conversa aberta, a primeira (ou a última). */
export function neighbor(list: string[], current: string | null, dir: 1 | -1): string | null {
  if (list.length === 0) return null;
  const i = current == null ? -1 : list.indexOf(current);
  if (i < 0) return dir === 1 ? (list[0] ?? null) : (list[list.length - 1] ?? null);
  return list[(i + dir + list.length) % list.length] ?? null;
}

/** Zoom seguinte entre as opções. */
export function nextZoom(options: readonly number[], current: number, dir: 1 | -1): number {
  const sorted = [...options].sort((a, b) => a - b);
  if (dir === 1) return sorted.find((z) => z > current) ?? sorted[sorted.length - 1] ?? current;
  return [...sorted].reverse().find((z) => z < current) ?? sorted[0] ?? current;
}

/** Setas na lista: sem conversa aberta, a primeira (ou a última); senão, a vizinha, parando nas pontas. */
export function arrowStep(len: number, at: number, dir: 1 | -1): number | null {
  if (len === 0) return null;
  if (at < 0) return dir === 1 ? 0 : len - 1;
  return Math.min(len - 1, Math.max(0, at + dir));
}
