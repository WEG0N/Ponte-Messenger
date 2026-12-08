// Chamadas (Fase 10): textos de estado, resultado e duração. Sem IO (testado em calls.test.ts).
import type { ActiveCall, CallEndReason, CallParticipant, CallQuality, CallView } from "./ipc/bindings";
import { t } from "./i18n";

const END: Record<CallEndReason, string> = {
  hangup: t("Chamada encerrada"),
  declined: t("Chamada recusada"),
  no_answer: t("Sem resposta"),
  elsewhere: t("Atendida em outro aparelho"),
  failed: t("A chamada caiu"),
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
      if (c.from_me) return t("Chamando…");
      if (c.group) return t("Chamada de voz em grupo recebida");
      return c.video ? t("Chamada de vídeo recebida") : t("Chamada de voz recebida");
    case "connecting":
      return c.awaiting_admission ? t("Aguardando aprovação…") : t("Conectando…");
    case "live":
      return c.live_since != null ? formatDuration((now - c.live_since) / 1000) : t("Em chamada");
    case "ended":
      return END[c.phase.reason];
  }
}

/** Qualidade da conexão (0.1.14): rótulo e quantas barras acender (de 3). Só durante a chamada. */
export function qualityInfo(c: ActiveCall): { label: string; bars: number; level: CallQuality } | null {
  if (c.phase.kind !== "live" || !c.quality) return null;
  switch (c.quality) {
    case "good":
      return { label: t("Conexão boa"), bars: 3, level: "good" };
    case "unstable":
      return { label: t("Conexão instável"), bars: 2, level: "unstable" };
    case "poor":
      return { label: t("Conexão ruim"), bars: 1, level: "poor" };
  }
}

/** Estado de um participante da chamada em grupo (como o servidor informa). */
export function participantLabel(p: CallParticipant): string {
  switch (p.state) {
    case "connected":
      return t("na chamada");
    case "ringing":
    case "":
      return "tocando";
    default:
      return "saiu";
  }
}

/** Reações oferecidas numa chamada em grupo (J10); as mesmas que o núcleo aceita. */
export const CALL_REACTIONS = ["👍", "❤️", "😂", "😮", "👏", "🙏"] as const;

/** Por quanto tempo uma reação fica na tela. */
export const REACTION_MS = 4000;

/** A reação do participante ainda aparece? */
export function visibleReaction(p: CallParticipant, now: number): string | null {
  if (!p.reaction || p.reaction_at == null) return null;
  return now - p.reaction_at < REACTION_MS ? p.reaction : null;
}

/** Nome de quem está num vídeo recebido (em 1:1, o contato). */
export function feedName(c: ActiveCall, jid: string | null | undefined): string {
  if (!jid) return c.name;
  return c.participants.find((p) => p.jid === jid)?.name ?? jid.split("@")[0] ?? jid;
}

/** Reações, mão e tela só existem em chamadas em grupo (e por link). */
export function isGroupCall(c: ActiveCall): boolean {
  return c.group != null || c.link != null;
}

/** Como o histórico descreve a chamada. */
export function outcomeLabel(c: CallView): { text: string; missed: boolean } {
  switch (c.outcome) {
    case "missed":
      return { text: t("Perdida"), missed: true };
    case "declined":
      return { text: c.from_me ? t("Recusada pelo contato") : t("Recusada"), missed: !c.from_me };
    case "no_answer":
      return { text: t("Sem resposta"), missed: false };
    case "failed":
      return { text: t("Não completada"), missed: false };
    case "answered":
      return { text: c.duration_secs > 0 ? formatDuration(c.duration_secs) : c.from_me ? t("Feita") : t("Recebida"), missed: false };
  }
}
