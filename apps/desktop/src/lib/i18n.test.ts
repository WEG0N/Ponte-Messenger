/// <reference types="vite/client" />
import { afterEach, describe, expect, it } from "vitest";
import en from "../locales/en.json";
import { plural, setLangForTests, systemLang, t } from "./i18n";

// Todo o código da interface, como texto (para conferir as chaves de tradução).
const sources = import.meta.glob(["../**/*.{ts,tsx}", "!../**/*.test.*", "!../lib/ipc/**", "!../generated/**"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

function keysIn(code: string): string[] {
  const out: string[] = [];
  const str = String.raw`"((?:[^"\\]|\\.)*)"`;
  for (const m of code.matchAll(new RegExp(String.raw`\bt\(\s*${str}`, "g"))) out.push(JSON.parse(`"${m[1]}"`));
  for (const m of code.matchAll(new RegExp(String.raw`\bplural\([^,]+,\s*${str},\s*${str}`, "g"))) {
    out.push(JSON.parse(`"${m[1]}"`), JSON.parse(`"${m[2]}"`));
  }
  return out;
}

const EN = en as Record<string, string>;
const holes = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort();

afterEach(() => setLangForTests("pt-BR"));

describe("idioma", () => {
  it("todo texto da interface tem tradução para o inglês, com os mesmos marcadores", () => {
    const keys = new Set(Object.values(sources).flatMap(keysIn));
    expect(keys.size).toBeGreaterThan(600);
    const missing = [...keys].filter((k) => !EN[k]);
    expect(missing).toEqual([]);
    const mismatched = [...keys].filter((k) => JSON.stringify(holes(k)) !== JSON.stringify(holes(EN[k] ?? "")));
    expect(mismatched).toEqual([]);
  });

  it("traduz, troca os marcadores e cai no português sem tradução", () => {
    expect(t("Conectado")).toBe("Conectado");
    setLangForTests("en");
    expect(t("Conectado")).toBe("Connected");
    expect(t("Chamada com {0}", { 0: "Ana" })).toBe("Call with Ana");
    expect(t("texto que não está no catálogo")).toBe("texto que não está no catálogo");
    expect(t("{0} s", {})).toBe("{0} s");
  });

  it("idioma do sistema", () => {
    expect(systemLang("pt-BR")).toBe("pt-BR");
    expect(systemLang("pt-PT")).toBe("pt-BR");
    expect(systemLang("en-US")).toBe("en");
    expect(systemLang(undefined)).toBe("en");
  });

  it("plural", () => {
    expect(plural(1, "{n} arquivo", "{n} arquivos")).toBe("1 arquivo");
    expect(plural(3, "{n} arquivo", "{n} arquivos")).toBe("3 arquivos");
  });
});

describe("mensagens do núcleo", () => {
  it("toda mensagem do núcleo tem tradução, com os mesmos marcadores", async () => {
    const list = (await import("../generated/core-messages.json")).default as string[];
    const core = (await import("../locales/en-core.json")).default as Record<string, string>;
    expect(list.length).toBeGreaterThan(100);
    expect(list.filter((m) => !core[m])).toEqual([]);
    expect(list.filter((m) => JSON.stringify(holes(m)) !== JSON.stringify(holes(core[m] ?? "")))).toEqual([]);
  });

  it("traduz o erro na hora de mostrar, inclusive com partes variáveis", async () => {
    const { errorText } = await import("./i18n");
    expect(errorText("sem conexão com o WhatsApp")).toBe("sem conexão com o WhatsApp");
    setLangForTests("en");
    expect(errorText("sem conexão com o WhatsApp")).toBe("no connection to WhatsApp");
    expect(errorText(new Error("muitas tentativas: espere 30 s"))).toBe("too many attempts: wait 30 s");
    expect(errorText("falha do motor: sem conexão com o WhatsApp")).toBe("engine failure: no connection to WhatsApp");
    expect(errorText("algo inesperado (x+y)")).toBe("algo inesperado (x+y)");
  });
});
