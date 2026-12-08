// Licenças de terceiros (L11): a lista gerada por `tools/licenses.py`, mais o que não vem de pacote (os modelos de
// transcrição e de tradução, baixados à parte). Sem IO (testada em licenses.test.ts).
import generated from "../generated/licenses.json";

export type Component = { name: string; version: string; license: string; url: string };

export const EXTRA: Component[] = [
  { name: "Modelo de fala Whisper base (ggml)", version: "—", license: "MIT", url: "https://github.com/openai/whisper" },
  { name: "Modelo de tradução MADLAD-400 3B (quantizado para o candle)", version: "—", license: "Apache-2.0", url: "https://huggingface.co/jbochi/madlad400-3b-mt" },
];

export function allComponents(): Component[] {
  return [...(generated.rust as Component[]), ...(generated.web as Component[]), ...EXTRA];
}

/** Filtra pelo nome ou pela licença. */
export function filterComponents(list: Component[], query: string): Component[] {
  const q = query.trim().toLowerCase();
  if (!q) return list;
  return list.filter((c) => c.name.toLowerCase().includes(q) || c.license.toLowerCase().includes(q));
}

/** Licenças com obrigação de abrir o código do programa inteiro (para revisar antes de distribuir). */
export function copyleft(list: Component[]): Component[] {
  return list.filter((c) => /\b(A?GPL|LGPL|SSPL|EUPL)\b/i.test(c.license) && !/\bOR\b/i.test(c.license));
}

/** Onde está o código-fonte desta versão (ADR 0012): definido na compilação da versão por `VITE_SOURCE_URL`. */
export function sourceUrl(env: Record<string, unknown> | undefined = (import.meta as { env?: Record<string, unknown> }).env): string | null {
  const u = env?.VITE_SOURCE_URL;
  return typeof u === "string" ? webUrl(u) : null;
}

export const AGPL_URL = "https://www.gnu.org/licenses/agpl-3.0.html";

/** Endereço clicável (os repositórios do npm vêm como `git+https://…`). */
export function webUrl(u: string): string | null {
  const s = u.replace(/^git\+/, "").replace(/\.git$/, "");
  return /^https:\/\//.test(s) ? s : null;
}
