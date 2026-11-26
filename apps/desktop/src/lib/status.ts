import type { ConnectionState, EngineKind } from "./ipc/bindings";
import { t } from "./i18n";

export type Tone = "ok" | "warn" | "danger" | "muted";

/** Texto e tom do estado de conexão, como a interface mostra. */
export function connectionLabel(state: ConnectionState): { text: string; tone: Tone } {
  switch (state.kind) {
    case "not_linked":
      return { text: t("Nenhuma conta vinculada"), tone: "muted" };
    case "pairing":
      return { text: t("Aguardando vinculação"), tone: "warn" };
    case "connecting":
      return { text: t("Conectando…"), tone: "warn" };
    case "connected":
      return { text: t("Conectado"), tone: "ok" };
    case "disconnected":
      return state.retry_in_secs != null
        ? { text: t("Sem conexão — nova tentativa em {0} s", { 0: state.retry_in_secs }), tone: "danger" }
        : { text: t("Sem conexão — tentando de novo"), tone: "danger" };
    case "logged_out":
      return { text: t("Desvinculado"), tone: "danger" };
    case "replaced":
      return { text: t("Sessão aberta em outro lugar"), tone: "danger" };
    case "client_outdated":
      return { text: t("Versão do Ponte Messenger recusada pelo WhatsApp"), tone: "danger" };
    case "temporarily_banned":
      return { text: t("Conta restrita temporariamente"), tone: "danger" };
    default: {
      const nunca: never = state;
      return nunca;
    }
  }
}

export function engineLabel(kind: EngineKind): string {
  switch (kind) {
    case "real":
      return t("WhatsApp");
    case "simulated":
      return t("Simulado (desenvolvimento): não conecta ao WhatsApp");
    case "none":
      return t("Nenhum (diagnóstico)");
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
  if (h > 0) return t("{0} h {1} min", { 0: h, 1: String(m).padStart(2, "0") });
  if (m > 0) return t("{0} min {1} s", { 0: m, 1: String(r).padStart(2, "0") });
  return t("{0} s", { 0: r });
}

/** Só dígitos e separadores comuns; 10 a 15 dígitos (DDI + DDD + número). Espelha a validação do núcleo. */
export function isPlausiblePhone(raw: string): boolean {
  if (!/^[\d\s+\-().]*$/.test(raw)) return false;
  const digits = raw.replace(/\D/g, "");
  return digits.length >= 10 && digits.length <= 15;
}
