import { describe, expect, it } from "vitest";
import { labelColor, matchQuickReplies, quickQuery } from "./quickReplies";

const items = [
  { id: "1", shortcut: "obrigado", message: "Obrigado pela preferência!", keywords: ["valeu"], count: 0 },
  { id: "2", shortcut: "Endereco", message: "Rua A, 10", keywords: [], count: 0 },
  { id: "3", shortcut: "oi", message: "Olá! Como posso ajudar?", keywords: [], count: 0 },
];

describe("respostas rápidas", () => {
  it("só sugere com a mensagem inteira em forma de /atalho", () => {
    expect(quickQuery("/")).toBe("");
    expect(quickQuery("/Obr")).toBe("obr");
    expect(quickQuery("oi /obr")).toBeNull();
    expect(quickQuery("/obr ")).toBeNull();
    expect(quickQuery("/a\nb")).toBeNull();
  });

  it("filtra pelo começo do atalho ou de uma palavra-chave", () => {
    expect(matchQuickReplies(items, "").map((q) => q.id)).toEqual(["1", "2", "3"]);
    expect(matchQuickReplies(items, "o").map((q) => q.id)).toEqual(["1", "3"]);
    expect(matchQuickReplies(items, "END").map((q) => q.id)).toEqual(["2"]);
    expect(matchQuickReplies(items, "val").map((q) => q.id)).toEqual(["1"]);
    expect(matchQuickReplies(items, "x")).toEqual([]);
  });

  it("cada índice de etiqueta tem uma cor estável", () => {
    expect(labelColor(0)).toBe(labelColor(0));
    expect(labelColor(1)).not.toBe(labelColor(0));
    expect(labelColor(-1)).toMatch(/^hsl\(\d+ /);
  });
});
