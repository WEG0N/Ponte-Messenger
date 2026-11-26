// Estado de entrega (C13): relógio (na fila), ✓ (servidor), ✓✓ (entregue), ✓✓ destacado (lida/reproduzida).
import type { MessageStatus } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { t } from "../../lib/i18n";

const LABEL: Record<MessageStatus, string> = {
  pending: t("Aguardando envio"),
  sent: t("Enviada"),
  delivered: t("Entregue"),
  read: t("Lida"),
  played: t("Reproduzida"),
};

export function statusLabel(s: MessageStatus, failed: boolean): string {
  return failed ? t("Não enviada") : LABEL[s];
}

/** `onOut`: dentro do balão de mensagem enviada (cores próprias para esse fundo). */
export function StatusIcon({ status, failed, onOut = false }: { status: MessageStatus; failed: boolean; onOut?: boolean }) {
  const label = statusLabel(status, failed);
  if (failed) {
    return (
      <span role="img" aria-label={label} title={label} className={`inline-flex ${onOut ? "text-bubble-out-text" : "text-danger"}`}>
        <Icon name="alert" size={14} />
      </span>
    );
  }
  const read = status === "read" || status === "played";
  const color = read ? (onOut ? "text-read-on-out" : "text-read") : onOut ? "text-bubble-out-meta" : "text-muted";
  const common = { width: 17, height: 11, viewBox: "0 0 17 11", fill: "none", stroke: "currentColor", strokeWidth: 1.7 };
  return (
    <span role="img" aria-label={label} title={label} className={`inline-flex shrink-0 ${color}`}>
      {status === "pending" ? (
        <svg width={13} height={13} viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth={1.3} aria-hidden>
          <circle cx="6" cy="6" r="4.8" />
          <path d="M6 3.2V6l1.8 1.2" strokeLinecap="round" />
        </svg>
      ) : status === "sent" ? (
        <svg {...common} aria-hidden>
          <path d="M2.5 5.8l3 3L12.5 1.8" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      ) : (
        <svg {...common} aria-hidden>
          <path d="M1 5.8l3 3L11 1.8" strokeLinecap="round" strokeLinejoin="round" />
          <path d="M7.4 8.3l.5.5L15 1.8" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      )}
    </span>
  );
}
