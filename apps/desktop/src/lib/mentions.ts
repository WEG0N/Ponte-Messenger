// Menções (C10): no texto, "@<número>"; na tela, "@Nome". Sem IO (testado em mentions.test.ts).
import type { MemberView, MentionView } from "./ipc/bindings";

export type MentionPart = string | { token: string; name: string; me: boolean };

/** Divide o texto nas menções conhecidas: "@5511…" vira a parte da pessoa; o resto fica como texto. */
export function splitMentions(
  text: string,
  mentions: MentionView[],
): MentionPart[] {
  const byToken = new Map(mentions.map((m) => [m.token, m]));
  const out: MentionPart[] = [];
  // Números, ou "all" (menção a todos), sem letra ou número colado depois.
  const re = /@(\d{5,20}|all)(?![\p{L}\p{N}])/gu;
  let last = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    const who = byToken.get(m[1]!);
    const before = m.index === 0 ? "" : text[m.index - 1]!;
    if (!who || /[\p{L}\p{N}]/u.test(before)) continue;
    if (m.index > last) out.push(text.slice(last, m.index));
    out.push({ token: who.token, name: who.name, me: who.me });
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

/** "@" sendo digitado logo antes do cursor: devolve o termo buscado e onde começa. */
export function mentionQuery(
  text: string,
  caret: number,
): { start: number; query: string } | null {
  const upto = text.slice(0, caret);
  const at = upto.lastIndexOf("@");
  if (at < 0) return null;
  const before = at === 0 ? "" : upto[at - 1]!;
  if (before && !/\s|[([{]/.test(before)) return null;
  const query = upto.slice(at + 1);
  if (query.length > 30 || /[\n@]/.test(query) || /\s{2}/.test(query))
    return null;
  return { start: at, query };
}

/** Token da menção a todos do grupo: no texto vai "@all" e a tela mostra "@todos". */
export const ALL_TOKEN = "all";

/** Mostrar "Todos" nas sugestões: termo vazio ou começo de "todos", "everyone" ou "all" (sem acentos). */
export function matchesAll(query: string): boolean {
  const q = query
    .trim()
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();
  return ["todos", "everyone", "all"].some((w) => w.startsWith(q));
}

/** Participantes cujo nome ou número combina com o termo (sem acentos), até `max`. */
export function matchCandidates(
  ms: MemberView[],
  query: string,
  max = 8,
): MemberView[] {
  const fold = (s: string) =>
    s
      .normalize("NFD")
      .replace(/\p{Diacritic}/gu, "")
      .toLowerCase();
  const q = fold(query.trim());
  return ms
    .filter((m) => !q || fold(m.name).includes(q) || m.jid.startsWith(q))
    .slice(0, max);
}

/** Troca o "@termo" digitado por "@<número> " da pessoa escolhida; devolve o texto e a nova posição do cursor. */
export function insertMention(
  text: string,
  start: number,
  caret: number,
  member: MemberView,
): { text: string; caret: number } {
  const token = member.jid.split("@")[0]!;
  const ins = `@${token} `;
  return {
    text: text.slice(0, start) + ins + text.slice(caret),
    caret: start + ins.length,
  };
}
