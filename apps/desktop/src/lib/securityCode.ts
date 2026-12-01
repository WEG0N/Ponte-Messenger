// Código de segurança (E07): 60 dígitos em 12 grupos de 5, como no celular.

/**
 * Liga a seção no painel do contato. Fica desligada até a Fase 15 confirmar, com o número de teste, que o código é
 * igual ao do celular: um código diferente faria a pessoa achar que a conversa foi interceptada.
 */
export const SECURITY_CODE_READY = false;

export function codeGroups(code: string): string[] {
  const digits = code.replace(/\D/g, "");
  if (digits.length !== 60) return [];
  return Array.from({ length: 12 }, (_, i) => digits.slice(i * 5, i * 5 + 5));
}
