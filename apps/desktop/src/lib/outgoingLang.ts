// Traduzir antes de enviar (0.1.14): as línguas oferecidas (as mesmas que o app aceita, em translate.rs) e a última
// escolhida em cada conversa, guardada só neste computador.
import { currentLang } from "./i18n";

export const OUTGOING_LANGS = ["en", "es", "pt", "fr", "de", "it", "nl", "pl", "ru", "tr", "ar", "hi", "ja", "zh"] as const;

const KEY = "ponte.traduzir-para";

/** Nome da língua na língua da interface ("inglês", "English"). */
export function langName(code: string): string {
  try {
    const n = new Intl.DisplayNames([currentLang() === "en" ? "en" : "pt-BR"], { type: "language" }).of(code);
    return n ?? code;
  } catch {
    return code;
  }
}

function read(): Record<string, string> {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "{}") as unknown;
    return v && typeof v === "object" ? (v as Record<string, string>) : {};
  } catch {
    return {};
  }
}

export function rememberedLang(chat: string): string | null {
  const l = read()[chat];
  return l && (OUTGOING_LANGS as readonly string[]).includes(l) ? l : null;
}

export function rememberLang(chat: string, lang: string) {
  const all = read();
  all[chat] = lang;
  try {
    localStorage.setItem(KEY, JSON.stringify(all));
  } catch {
    /* sem espaço: não é essencial */
  }
}
