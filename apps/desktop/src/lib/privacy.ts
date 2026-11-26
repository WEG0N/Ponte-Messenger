// Privacidade (Fase 11): textos das opções e temporizadores. Sem IO (testado em privacy.test.ts).
import type { PrivacyChoice, PrivacyKey } from "./ipc/bindings";

export const PRIVACY_LABEL: Record<PrivacyKey, string> = {
  last_seen: "Visto por último",
  online: "Online",
  photo: "Foto do perfil",
  about: "Recado",
  read_receipts: "Confirmação de leitura",
  group_add: "Quem pode me adicionar a grupos",
  calls: "Quem pode me ligar",
};

export const CHOICE_LABEL: Record<PrivacyChoice, string> = {
  everyone: "Todos",
  contacts: "Meus contatos",
  contacts_except: "Meus contatos, exceto…",
  nobody: "Ninguém",
  match_last_seen: "Igual ao visto por último",
  known: "Só conhecidos (silencia desconhecidos)",
};

/** Os mesmos temporizadores que o núcleo aceita. */
export const TIMER_OPTIONS = [
  { secs: 0, label: "Desligado" },
  { secs: 86_400, label: "24 horas" },
  { secs: 604_800, label: "7 dias" },
  { secs: 7_776_000, label: "90 dias" },
] as const;

/** Confirmação de leitura: "Ninguém" quer dizer desligada. */
export function receiptsOn(value: PrivacyChoice): boolean {
  return value !== "nobody";
}
