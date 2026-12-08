// "Desfazer" (rodada 0.1.12): um aviso no rodapé por alguns segundos depois de arquivar, apagar para mim ou sair
// de um grupo. As ações que não dá para voltar no WhatsApp (apagar para mim, sair do grupo) só acontecem quando o
// aviso some; até lá, o que foi apagado fica escondido nesta tela. As que dá para voltar (arquivar) acontecem na
// hora, e o Desfazer faz o contrário.
import { useSyncExternalStore } from "react";

export const UNDO_MS = 6000;
/** No máximo estes avisos ao mesmo tempo; um quarto confirma o mais antigo. */
const MAX_SHOWN = 3;

export type UndoEntry = { id: number; text: string };

type Entry = UndoEntry & {
  /** Adiada: o que acontece quando o aviso some. */
  commit?: () => Promise<unknown>;
  /** Feita na hora: o que o Desfazer faz. */
  revert?: () => Promise<unknown>;
  hide: string[];
  timer: ReturnType<typeof setTimeout>;
  onError?: (e: unknown) => void;
};

let entries: Entry[] = [];
let hidden = new Set<string>();
let seq = 0;
const subs = new Set<() => void>();
let shown: UndoEntry[] = [];

function emit() {
  shown = entries.map(({ id, text }) => ({ id, text }));
  for (const f of subs) f();
}

function subscribe(f: () => void) {
  subs.add(f);
  return () => {
    subs.delete(f);
  };
}

/** Chave de uma mensagem escondida enquanto o apagar espera. */
export function hideKey(chat: string, id: string): string {
  return `${chat}\u0000${id}`;
}

function take(id: number): Entry | undefined {
  const e = entries.find((x) => x.id === id);
  if (!e) return undefined;
  clearTimeout(e.timer);
  entries = entries.filter((x) => x.id !== id);
  return e;
}

function unhide(keys: string[]) {
  if (keys.length === 0) return;
  hidden = new Set(hidden);
  for (const k of keys) hidden.delete(k);
}

/** O aviso acabou (tempo, fechar ou um novo aviso empurrou): a ação adiada acontece agora. */
function finish(id: number) {
  const e = take(id);
  if (!e) return;
  emit();
  if (!e.commit) return;
  e.commit()
    .catch((err: unknown) => e.onError?.(err))
    .finally(() => {
      // Apagou de verdade: a lista recarrega sem a mensagem; falhou: ela volta a aparecer.
      unhide(e.hide);
      emit();
    });
}

function push(e: Omit<Entry, "id" | "timer">): number {
  const id = ++seq;
  const timer = setTimeout(() => finish(id), UNDO_MS);
  entries = [...entries, { ...e, id, timer }];
  while (entries.length > MAX_SHOWN) finish(entries[0]!.id);
  emit();
  return id;
}

/** Ação adiada: esconde `hide` na hora e só faz `commit` quando o aviso some, a menos que desfaça. */
export function later(text: string, commit: () => Promise<unknown>, opts: { hide?: string[]; onError?: (e: unknown) => void } = {}): number {
  const hide = opts.hide ?? [];
  if (hide.length > 0) {
    hidden = new Set(hidden);
    for (const k of hide) hidden.add(k);
  }
  return push({ text, commit, hide, onError: opts.onError });
}

/** Ação já feita: o Desfazer chama `revert`. */
export function done(text: string, revert: () => Promise<unknown>, onError?: (e: unknown) => void): number {
  return push({ text, revert, hide: [], onError });
}

/** Desfazer: a adiada não acontece; a feita volta atrás. */
export function undo(id: number) {
  const e = take(id);
  if (!e) return;
  unhide(e.hide);
  emit();
  e.revert?.().catch((err: unknown) => e.onError?.(err));
}

/** Fechar o aviso: a adiada acontece já. */
export function dismiss(id: number) {
  finish(id);
}

/** Fechando o app: tudo o que espera acontece agora. */
export function flushAll() {
  for (const e of [...entries]) finish(e.id);
}

export function useUndoEntries(): UndoEntry[] {
  return useSyncExternalStore(subscribe, () => shown);
}

/** Mensagens escondidas enquanto o apagar espera o Desfazer. */
export function useHidden(): Set<string> {
  return useSyncExternalStore(subscribe, () => hidden);
}
