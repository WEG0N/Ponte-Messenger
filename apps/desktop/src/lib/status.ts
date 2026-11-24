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
        : { text: "Desconectado", tone: "danger" };
    case "logged_out":
      return { text: "Desvinculado pelo celular", tone: "danger" };
  }
}

export function engineLabel(kind: EngineKind): string {
  switch (kind) {
    case "none":
      return "Nenhum: a vinculação de conta chega na Fase 3";
    case "simulated":
      return "Simulado (desenvolvimento): não conecta ao WhatsApp";
  }
}
