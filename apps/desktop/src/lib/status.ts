import type { ConnectionState, EngineKind } from "./ipc/bindings";

export type Tone = "ok" | "warn" | "danger" | "muted";

/** Texto e tom do estado de conexão, como a interface mostra. */
export function connectionLabel(state: ConnectionState): { text: string; tone: Tone } {
  switch (state.kind) {
    case "not_linked":
      return { text: "Nenhuma conta vinculada", tone: "muted" };
    case "pairing":
      return { text: "Aguardando vinculação", tone: "warn" };
    case "connecting":
      return { text: "Conectando…", tone: "warn" };
    case "connected":
      return { text: "Conectado", tone: "ok" };
    case "disconnected":
      return state.retry_in_secs != null
        ? { text: `Sem conexão — nova tentativa em ${state.retry_in_secs} s`, tone: "danger" }
        : { text: "Sem conexão — tentando de novo", tone: "danger" };
    case "logged_out":
      return { text: "Desvinculado", tone: "danger" };
    case "replaced":
      return { text: "Sessão aberta em outro lugar", tone: "danger" };
    case "client_outdated":
      return { text: "Versão do Ponte Messenger recusada pelo WhatsApp", tone: "danger" };
    case "temporarily_banned":
      return { text: "Conta restrita temporariamente", tone: "danger" };
    default: {
      const nunca: never = state;
      return nunca;
    }
  }
}

export function engineLabel(kind: EngineKind): string {
  switch (kind) {
    case "real":
      return "WhatsApp";
    case "simulated":
      return "Simulado (desenvolvimento): não conecta ao WhatsApp";
    case "none":
      return "Nenhum (diagnóstico)";
    default: {
      const nunca: never = kind;
      return nunca;
    }
  }
}

/** "2 h 05 min", "4 min 10 s", "35 s". */
export function formatDuration(totalSecs: number): string {
  const s = Math.max(0, Math.floor(totalSecs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  if (h > 0) return `${h} h ${String(m).padStart(2, "0")} min`;
  if (m > 0) return `${m} min ${String(r).padStart(2, "0")} s`;
  return `${r} s`;
}

/** Só dígitos e separadores comuns; 10 a 15 dígitos (DDI + DDD + número). Espelha a validação do núcleo. */
export function isPlausiblePhone(raw: string): boolean {
  if (!/^[\d\s+\-().]*$/.test(raw)) return false;
  const digits = raw.replace(/\D/g, "");
  return digits.length >= 10 && digits.length <= 15;
}
