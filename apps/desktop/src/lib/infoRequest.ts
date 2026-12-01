// Pedido para abrir os dados do contato ou do grupo junto com a conversa (cartão de perfil > "Dados").

const pending = new Set<string>();
const EVENT = "ponte:open-info";

/** Pede para a conversa `jid` abrir o painel de dados (agora, se já estiver aberta, ou ao abrir). */
export function requestInfo(jid: string) {
  pending.add(jid);
  window.dispatchEvent(new CustomEvent(EVENT, { detail: jid }));
}

/** A conversa `jid` consome o pedido pendente (ao montar). */
export function takeInfoRequest(jid: string): boolean {
  return pending.delete(jid);
}

/** Avisa a conversa já aberta; devolve a função que para de ouvir. */
export function onInfoRequest(jid: string, open: () => void): () => void {
  const h = (e: Event) => {
    if ((e as CustomEvent<string>).detail === jid && pending.delete(jid)) open();
  };
  window.addEventListener(EVENT, h);
  return () => window.removeEventListener(EVENT, h);
}
