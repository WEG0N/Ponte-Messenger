// Seleção múltipla de mensagens (C22): o texto copiado e o que cada ação faz com o conjunto.
import type { MessageView } from "./ipc/bindings";
import { formatMessageTime } from "./format";
import { t } from "./i18n";

/** As selecionadas na ordem da conversa (mais antiga primeiro). */
export function inOrder(all: MessageView[], ids: ReadonlySet<string>): MessageView[] {
  return all.filter((m) => ids.has(m.id));
}

/** Texto para copiar, como no app oficial: "[10:42] Ana: texto", uma por linha. Sem texto, o tipo ("Foto"). */
export function copyText(msgs: MessageView[], fallbackName: string): string {
  return msgs
    .filter((m) => !m.revoked && !m.view_once)
    .map((m) => {
      const who = m.from_me ? t("Você") : (m.sender_name ?? fallbackName);
      const body = m.body ?? m.placeholder ?? t("Mensagem");
      return `[${formatMessageTime(m.ts_ms)}] ${who}: ${body}`;
    })
    .join("\n");
}

/** Favoritar todas, ou desfavoritar se todas já são favoritas. */
export function starTarget(msgs: MessageView[]): boolean {
  return !msgs.every((m) => m.starred);
}

/** Dá para encaminhar: nenhuma apagada, de visualização única ou linha de sistema. */
export function canForwardAll(msgs: MessageView[]): boolean {
  return msgs.length > 0 && msgs.every((m) => !m.revoked && !m.view_once && m.kind !== "system" && (m.body != null || m.media != null));
}
