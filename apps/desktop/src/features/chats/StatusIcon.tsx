// Estado de entrega (C13): relógio (na fila), ✓ (servidor), ✓✓ (entregue), ✓✓ destacado (lida/reproduzida).
import type { MessageStatus } from "../../lib/ipc/bindings";

const LABEL: Record<MessageStatus, string> = {
  pending: "Aguardando envio",
  sent: "Enviada",
  delivered: "Entregue",
  read: "Lida",
  played: "Reproduzida",
};

export function statusLabel(s: MessageStatus, failed: boolean): string {
  return failed ? "Não enviada" : LABEL[s];
}

/** `onAccent`: sobre o balão colorido das mensagens enviadas (cores com contraste para esse fundo). */
export function StatusIcon({ status, failed, onAccent = false }: { status: MessageStatus; failed: boolean; onAccent?: boolean }) {
  const label = statusLabel(status, failed);
  if (failed) {
    return (
      <span role="img" aria-label={label} title={label} className={onAccent ? "text-white" : "text-danger"}>
        ⚠
      </span>
    );
  }
  const read = status === "read" || status === "played";
  const color = read ? (onAccent ? "text-[#bfefff]" : "text-[#1d9bf0]") : onAccent ? "text-white/75" : "text-muted";
  const common = { width: 16, height: 11, viewBox: "0 0 16 11", fill: "none", stroke: "currentColor", strokeWidth: 1.6 };
  return (
    <span role="img" aria-label={label} title={label} className={`inline-flex align-middle ${color}`}>
      {status === "pending" ? (
        <svg width={12} height={12} viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth={1.4} aria-hidden>
          <circle cx="6" cy="6" r="4.8" />
          <path d="M6 3.2V6l1.8 1.2" strokeLinecap="round" />
        </svg>
      ) : status === "sent" ? (
        <svg {...common} aria-hidden>
          <path d="M2 5.8l3 3L12 1.8" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      ) : (
        <svg {...common} aria-hidden>
          <path d="M1 5.8l3 3L11 1.8" strokeLinecap="round" strokeLinejoin="round" />
          <path d="M7.2 8.2l.6.6L14.8 1.8" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      )}
    </span>
  );
}
