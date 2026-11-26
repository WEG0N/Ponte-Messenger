import { describe, expect, it } from "vitest";
import { pollProblem, share, toggleChoice, withSpareField } from "./polls";

describe("enquetes", () => {
  it("valida o rascunho como o núcleo", () => {
    expect(pollProblem("Pizza?", ["Sim", " Não ", ""])).toBeNull();
    expect(pollProblem("  ", ["a", "b"])).toBe("Escreva a pergunta");
    expect(pollProblem("q", ["a", " "])).toBe("Adicione pelo menos 2 opções");
    expect(pollProblem("q", ["a", "A"])).toBe("Há opções repetidas");
    expect(pollProblem("q", Array.from({ length: 13 }, (_, i) => String(i)))).toBe("No máximo 12 opções");
    expect(pollProblem("q", ["x".repeat(101), "b"])).toBe("Opção longa demais");
  });

  it("mantém um campo vazio no fim", () => {
    expect(withSpareField([])).toEqual(["", ""]);
    expect(withSpareField(["a", ""])).toEqual(["a", ""]);
    expect(withSpareField(["a", "b"])).toEqual(["a", "b", ""]);
    expect(withSpareField(["a", "b", "", ""])).toEqual(["a", "b", ""]);
    expect(withSpareField(Array.from({ length: 12 }, (_, i) => String(i)))).toHaveLength(12);
  });

  it("alterna o voto", () => {
    expect(toggleChoice([], "a", false)).toEqual(["a"]);
    expect(toggleChoice(["a"], "b", false)).toEqual(["b"]);
    expect(toggleChoice(["a"], "a", false)).toEqual([]);
    expect(toggleChoice(["a"], "b", true)).toEqual(["a", "b"]);
    expect(toggleChoice(["a", "b"], "a", true)).toEqual(["b"]);
  });

  it("calcula a barra", () => {
    expect(share(0, 0)).toBe(0);
    expect(share(1, 3)).toBe(33);
    expect(share(2, 2)).toBe(100);
  });
});
