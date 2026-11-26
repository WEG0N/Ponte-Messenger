// Idioma da interface (L07). O texto em português é a própria chave (como no gettext): o português aparece como está, e
// o inglês vem do catálogo `locales/en.json`. O idioma é lido uma vez, ao abrir: trocar recarrega a janela, para que
// listas e rótulos calculados na carga dos módulos também mudem. Sem tradução, aparece o português.
import en from "../locales/en.json";
import enCore from "../locales/en-core.json";

export type Lang = "pt-BR" | "en";
export type LangChoice = Lang | "system";

const KEY = "ponte.lang";
const EN = en as Record<string, string>;

function stored(): Lang | null {
  try {
    const v = localStorage.getItem(KEY);
    return v === "pt-BR" || v === "en" ? v : null;
  } catch {
    return null;
  }
}

/** Português para quem usa o Windows em português; inglês para os demais. */
export function systemLang(language: string | undefined = globalThis.navigator?.language): Lang {
  return language?.toLowerCase().startsWith("pt") ? "pt-BR" : "en";
}

let lang: Lang = stored() ?? systemLang();
if (typeof document !== "undefined") document.documentElement.lang = lang;

export function currentLang(): Lang {
  return lang;
}

/** O que está escolhido nas Configurações. */
export function langChoice(): LangChoice {
  return stored() ?? "system";
}

/** Troca o idioma e recarrega a janela. */
export function setLangChoice(choice: LangChoice) {
  try {
    if (choice === "system") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, choice);
  } catch {
    /* sem armazenamento: fica o idioma atual */
  }
  location.reload();
}

/** Só para testes: muda o idioma sem recarregar. */
export function setLangForTests(l: Lang) {
  lang = l;
}

/** Traduz `pt` e troca `{nome}` pelos valores. */
export function t(pt: string, vars?: Record<string, string | number>): string {
  const s = lang === "en" ? (EN[pt] ?? pt) : pt;
  if (!vars) return s;
  return s.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
}

/** "1 arquivo" / "3 arquivos": a forma certa para a quantidade (as duas formas passam pelo catálogo). */
export function plural(n: number, one: string, many: string): string {
  return t(n === 1 ? one : many, { n });
}

// Mensagens do núcleo (Rust): chegam prontas, em português. As fixas casam direto; as que têm partes variáveis
// ("falha no vídeo: …") casam pelo molde, e as partes também passam pela tradução.
const CORE = enCore as Record<string, string>;
const escapeRe = (x: string) => x.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const MOLDES = Object.keys(CORE)
  .filter((k) => /\{\d+\}/.test(k))
  .map((k) => ({ k, re: new RegExp("^" + k.split(/\{\d+\}/).map(escapeRe).join("(.+?)") + "$", "s") }))
  .sort((a, b) => b.k.length - a.k.length);

function core(s: string, depth = 0): string {
  const exact = CORE[s];
  if (exact) return exact;
  if (depth > 2) return s;
  for (const m of MOLDES) {
    const hit = m.re.exec(s);
    if (hit) {
      const parts = hit.slice(1).map((p) => core(p, depth + 1));
      return (CORE[m.k] ?? m.k).replace(/\{(\d+)\}/g, (x, i: string) => parts[Number(i)] ?? x);
    }
  }
  return s;
}

/** Texto de um erro para mostrar: as mensagens do núcleo vêm traduzidas para o idioma da interface. */
export function errorText(e: unknown): string {
  const s = String(e instanceof Error ? e.message : e);
  if (lang !== "en") return s;
  return core(s);
}
