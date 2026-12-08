// Copiar com um clique (0.1.14): acha na mensagem o que costuma ser copiado à mão — Pix copia e cola, chave Pix,
// linha digitável de boleto, CPF, CNPJ e CEP — e oferece copiar já no formato que os apps de banco aceitam.
// Tudo local e por expressão regular; CPF e CNPJ só contam com os dígitos verificadores certos.

export type CopyKind = "pix_code" | "pix_key" | "boleto" | "cpf" | "cnpj" | "cep";
export type Copyable = { kind: CopyKind; value: string };

const digits = (s: string) => s.replace(/\D/g, "");

export function validCpf(s: string): boolean {
  const d = digits(s);
  if (d.length !== 11 || /^(\d)\1{10}$/.test(d)) return false;
  const dv = (n: number) => {
    let sum = 0;
    for (let i = 0; i < n; i++) sum += Number(d[i]) * (n + 1 - i);
    const r = (sum * 10) % 11;
    return r === 10 ? 0 : r;
  };
  return dv(9) === Number(d[9]) && dv(10) === Number(d[10]);
}

export function validCnpj(s: string): boolean {
  const d = digits(s);
  if (d.length !== 14 || /^(\d)\1{13}$/.test(d)) return false;
  const dv = (n: number) => {
    const w = n === 12 ? [5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2] : [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
    const sum = w.reduce((a, x, i) => a + x * Number(d[i]), 0);
    const r = sum % 11;
    return r < 2 ? 0 : 11 - r;
  };
  return dv(12) === Number(d[12]) && dv(13) === Number(d[13]);
}

const UUID = /\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b/i;
const EMAIL = /[\w.+-]+@[\w-]+(?:\.[\w-]+)+/;
const PHONE = /(?:\+?55\s?)?\(?\d{2}\)?\s?9?\s?\d{4}[-\s]?\d{4}/;

/** O que dá para copiar nesta mensagem, sem repetir valores, na ordem em que aparecem (no máximo 4). */
export function findCopyables(text: string): Copyable[] {
  const out: Copyable[] = [];
  const add = (kind: CopyKind, value: string) => {
    if (value && !out.some((c) => c.value === value)) out.push({ kind, value });
  };
  // Pix copia e cola (BR Code): começa com 000201 e cita br.gov.bcb.pix.
  for (const m of text.matchAll(/000201\S{20,}/g)) {
    if (/br\.gov\.bcb\.pix/i.test(m[0])) add("pix_code", m[0]);
  }
  // Chave Pix: o que vem logo depois de "pix" na mesma linha (chave aleatória, e-mail, telefone, CPF ou CNPJ).
  for (const m of text.matchAll(/\bpix\b[^\n]{0,80}/gi)) {
    const after = m[0].slice(3);
    const key =
      UUID.exec(after)?.[0] ??
      EMAIL.exec(after)?.[0] ??
      /\d{2}\.?\d{3}\.?\d{3}\/?\d{4}-?\d{2}/.exec(after)?.[0] ??
      /\d{3}\.?\d{3}\.?\d{3}-?\d{2}/.exec(after)?.[0] ??
      PHONE.exec(after)?.[0];
    if (!key) continue;
    if (UUID.test(key) || EMAIL.test(key)) add("pix_key", key.toLowerCase());
    else if (validCnpj(key) || validCpf(key)) add("pix_key", digits(key));
    else if (PHONE.test(key)) {
      const d = digits(key);
      add("pix_key", d.startsWith("55") && d.length >= 12 ? `+${d}` : `+55${d}`);
    }
  }
  // Boleto: 47 (bancário) ou 48 (contas de consumo) dígitos, com ou sem pontos e espaços.
  for (const m of text.matchAll(/\d[\d.\s-]{44,62}\d/g)) {
    const d = digits(m[0]);
    if ((d.length === 47 || (d.length === 48 && d.startsWith("8"))) && !/^(\d)\1+$/.test(d)) add("boleto", d);
  }
  for (const m of text.matchAll(/\b\d{2}\.\d{3}\.\d{3}\/\d{4}-\d{2}\b/g)) if (validCnpj(m[0])) add("cnpj", digits(m[0]));
  for (const m of text.matchAll(/\b\d{3}\.\d{3}\.\d{3}-\d{2}\b/g)) if (validCpf(m[0])) add("cpf", digits(m[0]));
  // CPF só com dígitos: precisa da palavra "CPF" por perto (11 dígitos soltos costumam ser telefone).
  for (const m of text.matchAll(/\bcpf\b\D{0,12}(\d{11})\b/gi)) if (validCpf(m[1]!)) add("cpf", m[1]!);
  for (const m of text.matchAll(/\b\d{5}-\d{3}\b/g)) add("cep", m[0]);
  // Uma chave Pix que também é CPF/CNPJ não aparece duas vezes (`add` ignora valores repetidos).
  return out.slice(0, 4);
}
