// Marcar várias conversas na lista (0.1.14): Ctrl+clique alterna uma, Shift+clique marca do último clique até
// aquela, na ordem em que a lista mostra. Com alguma marcada, um clique simples também alterna.

/** Nova seleção depois de um clique em `target`. `anchor` é a última conversa clicada com Ctrl ou sozinha. */
export function pickChats(order: string[], current: ReadonlySet<string>, anchor: string | null, target: string, range: boolean): Set<string> {
  const next = new Set(current);
  if (range && anchor != null) {
    const a = order.indexOf(anchor);
    const b = order.indexOf(target);
    if (a >= 0 && b >= 0) {
      const [lo, hi] = a < b ? [a, b] : [b, a];
      for (let i = lo; i <= hi; i++) next.add(order[i]!);
      return next;
    }
  }
  if (next.has(target)) next.delete(target);
  else next.add(target);
  return next;
}

/** O que oferecer para as marcadas: ler (se alguma tem não lidas) e arquivar ou desarquivar. */
export function pickActions(chats: { unread: number; marked_unread: boolean; archived?: boolean }[]): { read: boolean; archived: boolean } {
  return {
    read: chats.some((c) => c.unread > 0 || c.marked_unread),
    archived: chats.length > 0 && chats.every((c) => c.archived === true),
  };
}
