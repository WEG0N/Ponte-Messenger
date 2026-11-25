import { describe, expect, it } from "vitest";
import { parseInline, parseMessage, plainText } from "./formatting";

describe("parseInline", () => {
  it("negrito, itálico, tachado e código", () => {
    expect(parseInline("*oi*")).toEqual([{ t: "b", c: [{ t: "text", v: "oi" }] }]);
    expect(parseInline("um _dois_ três")).toEqual([
      { t: "text", v: "um " },
      { t: "i", c: [{ t: "text", v: "dois" }] },
      { t: "text", v: " três" },
    ]);
    expect(parseInline("~não~.")).toEqual([{ t: "s", c: [{ t: "text", v: "não" }] }, { t: "text", v: "." }]);
    expect(parseInline("use `x*y*z`")).toEqual([{ t: "text", v: "use " }, { t: "code", v: "x*y*z" }]);
  });

  it("aninhado", () => {
    expect(parseInline("*negrito _e itálico_*")).toEqual([
      { t: "b", c: [{ t: "text", v: "negrito " }, { t: "i", c: [{ t: "text", v: "e itálico" }] }] },
    ]);
  });

  it("marcadores no meio de palavras ou com espaço continuam texto", () => {
    for (const s of ["2*3*4", "nome_do_arquivo", "* não fecha", "_ espaço_", "*espaço *", "**", "a*b"]) {
      expect(parseInline(s)).toEqual([{ t: "text", v: s }]);
    }
  });

  it("não atravessa quebras de linha", () => {
    expect(parseInline("*a\nb*")).toEqual([{ t: "text", v: "*a\nb*" }]);
  });
});

describe("parseMessage", () => {
  it("monoespaçado não é formatado", () => {
    expect(parseMessage("```*x* _y_```")).toEqual([{ t: "pre", v: "*x* _y_" }]);
  });

  it("listas, citação e parágrafos", () => {
    expect(parseMessage("Compras:\n- pão\n- *leite*\n1. um\n2. dois\n> citado")).toEqual([
      { t: "p", c: [{ t: "text", v: "Compras:" }] },
      { t: "ul", items: [[{ t: "text", v: "pão" }], [{ t: "b", c: [{ t: "text", v: "leite" }] }]] },
      { t: "ol", start: 1, items: [[{ t: "text", v: "um" }], [{ t: "text", v: "dois" }]] },
      { t: "quote", c: [{ t: "text", v: "citado" }] },
    ]);
  });

  it("parágrafo preserva as quebras de linha", () => {
    expect(parseMessage("linha 1\nlinha 2")).toEqual([{ t: "p", c: [{ t: "text", v: "linha 1\nlinha 2" }] }]);
  });

  it("texto sem marcadores para prévias", () => {
    expect(plainText("*Oi* _tudo_ bem?")).toBe("Oi tudo bem?");
  });
});
