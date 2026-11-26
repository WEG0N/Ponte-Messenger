// Chamadas (Fase 10): textos de estado, resultado e duração. Sem IO (testado em calls.test.ts).
import type { ActiveCall, CallEndReason, CallParticipant, CallView } from "./ipc/bindings";

const END: Record<CallEndReason, string> = {
  hangup: "Chamada encerrada",
  declined: "Chamada recusada",
  no_answer: "Sem resposta",
  elsewhere: "Atendida em outro aparelho",
  failed: "A chamada caiu",
};

/** "1:05", "12:30", "1:02:03". */
export function formatDuration(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${r}` : `${m}:${r}`;
}

/** Texto do estado da chamada na tela. */
export function phaseLabel(c: ActiveCall, now: number): string {
  switch (c.phase.kind) {
    case "ringing":
      if (c.from_me) return "Chamando…";
      if (c.group) return "Chamada de voz em grupo recebida";
      return c.video ? "Chamada de vídeo recebida" : "Chamada de voz recebida";
    case "connecting":
      return "Conectando…";
    case "live":
      return c.live_since != null ? formatDuration((now - c.live_since) / 1000) : "Em chamada";
    case "ended":
      return END[c.phase.reason];
  }
}

/** Estado de um participante da chamada em grupo (como o servidor informa). */
export function participantLabel(p: CallParticipant): string {
  switch (p.state) {
    case "connected":
      return "na chamada";
    case "ringing":
    case "":
      return "tocando";
    default:
      return "saiu";
  }
}

/** Como o histórico descreve a chamada. */
export function outcomeLabel(c: CallView): { text: string; missed: boolean } {
  switch (c.outcome) {
    case "missed":
      return { text: "Perdida", missed: true };
    case "declined":
      return { text: c.from_me ? "Recusada pelo contato" : "Recusada", missed: !c.from_me };
    case "no_answer":
      return { text: "Sem resposta", missed: false };
    case "failed":
      return { text: "Não completada", missed: false };
    case "answered":
      return { text: c.duration_secs > 0 ? formatDuration(c.duration_secs) : c.from_me ? "Feita" : "Recebida", missed: false };
  }
}
