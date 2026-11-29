// "O que há de novo" (Fase 14b): na primeira abertura depois de atualizar, as notas das versões novas desde a última
// aberta. Na instalação nova, só registra a versão. Sem IO além do armazenamento local (testado em whatsnew.test.ts).
import changelog from "../generated/changelog.json";

export type Release = { version: string; notes: string; notes_en?: string };
const KEY = "ponte.lastVersion";

/** -1, 0 ou 1 comparando "x.y.z". */
export function compareVersions(a: string, b: string): number {
  const pa = a.split(".").map((n) => Number.parseInt(n, 10) || 0);
  const pb = b.split(".").map((n) => Number.parseInt(n, 10) || 0);
  for (let i = 0; i < 3; i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (d) return d > 0 ? 1 : -1;
  }
  return 0;
}

/** As notas a mostrar: versões depois de `last` até `current`, da mais nova para a mais antiga. */
export function notesBetween(list: Release[], last: string | null, current: string): Release[] {
  if (last == null || compareVersions(current, last) <= 0) return [];
  return list.filter((r) => compareVersions(r.version, last) > 0 && compareVersions(r.version, current) <= 0);
}

/** Lê e atualiza a última versão aberta; devolve as notas a mostrar agora. */
export function takeWhatsNew(current: string, list: Release[] = changelog as Release[]): Release[] {
  let last: string | null = null;
  try {
    last = localStorage.getItem(KEY);
    localStorage.setItem(KEY, current);
  } catch {
    return [];
  }
  return notesBetween(list, last, current);
}
