// Enquetes (C17): regras do rascunho (iguais às do núcleo) e a escolha ao votar.
import { t } from "./i18n";

export const POLL_MAX_OPTIONS = 12;

/** Opções preenchidas, sem espaços nas pontas. */
export function filledOptions(options: string[]): string[] {
  return options.map((o) => o.trim()).filter((o) => o.length > 0);
}

/** Motivo de não poder enviar, ou `null` se o rascunho está bom. */
export function pollProblem(question: string, options: string[]): string | null {
  const q = question.trim();
  if (!q) return t("Escreva a pergunta");
  if ([...q].length > 255) return t("Pergunta longa demais");
  const opts = filledOptions(options);
  if (opts.length < 2) return t("Adicione pelo menos 2 opções");
  if (opts.length > POLL_MAX_OPTIONS) return t("No máximo 12 opções");
  if (opts.some((o) => [...o].length > 100)) return t("Opção longa demais");
  if (new Set(opts.map((o) => o.toLowerCase())).size !== opts.length) return t("Há opções repetidas");
  return null;
}

/** Campos do formulário: sempre um campo vazio no fim para a próxima opção, até o máximo. */
export function withSpareField(options: string[]): string[] {
  const out = [...options];
  while (out.length > 2 && out.at(-1)?.trim() === "" && out.at(-2)?.trim() === "") out.pop();
  if (out.length < POLL_MAX_OPTIONS && out[out.length - 1]?.trim() !== "") out.push("");
  while (out.length < 2) out.push("");
  return out;
}

/** O voto depois de clicar em `option`: em escolha única troca (ou tira, se já era essa); em múltipla, alterna. */
export function toggleChoice(current: string[], option: string, multiple: boolean): string[] {
  const has = current.includes(option);
  if (!multiple) return has ? [] : [option];
  return has ? current.filter((o) => o !== option) : [...current, option];
}

/** Parte da barra (0 a 100) de uma opção. */
export function share(votes: number, voters: number): number {
  return voters > 0 ? Math.round((votes / voters) * 100) : 0;
}
