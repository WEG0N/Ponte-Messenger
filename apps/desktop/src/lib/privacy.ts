// Privacidade (Fase 11): textos das opções e temporizadores. Sem IO (testado em privacy.test.ts).
import type { PrivacyChoice, PrivacyKey } from "./ipc/bindings";
import { t } from "./i18n";

export const PRIVACY_LABEL: Record<PrivacyKey, string> = {
  last_seen: t("Visto por último"),
  online: t("Online"),
  photo: t("Foto do perfil"),
  about: t("Recado"),
  read_receipts: t("Confirmação de leitura"),
  group_add: t("Quem pode me adicionar a grupos"),
  calls: t("Quem pode me ligar"),
};

export const CHOICE_LABEL: Record<PrivacyChoice, string> = {
  everyone: t("Todos"),
  contacts: t("Meus contatos"),
  contacts_except: t("Meus contatos, exceto…"),
  nobody: t("Ninguém"),
  match_last_seen: t("Igual ao visto por último"),
  known: t("Só conhecidos (silencia desconhecidos)"),
};

/** Os mesmos temporizadores que o núcleo aceita. */
export const TIMER_OPTIONS = [
  { secs: 0, label: t("Desligado") },
  { secs: 86_400, label: t("24 horas") },
  { secs: 604_800, label: t("7 dias") },
  { secs: 7_776_000, label: t("90 dias") },
] as const;

/** Confirmação de leitura: "Ninguém" quer dizer desligada. */
export function receiptsOn(value: PrivacyChoice): boolean {
  return value !== "nobody";
}
