import { describe, expect, it } from "vitest";
import { applyFormat, formatForKey } from "./formatBar";

describe("barra de formatação", () => {
  it("marca e desmarca o trecho", () => {
    expect(applyFormat("oi mundo", 3, 8, "bold")).toEqual({ text: "oi *mundo*", start: 4, end: 9 });
    expect(applyFormat("oi *mundo*", 4, 9, "bold")).toEqual({ text: "oi mundo", start: 3, end: 8 });
    expect(applyFormat("oi *mundo*", 3, 10, "bold")).toEqual({ text: "oi mundo", start: 3, end: 8 });
    expect(applyFormat("a b", 0, 3, "mono")).toEqual({ text: "```a b```", start: 3, end: 6 });
  });

  it("deixa os espaços das pontas de fora", () => {
    expect(applyFormat("oi mundo ", 2, 9, "italic")).toEqual({ text: "oi _mundo_ ", start: 4, end: 9 });
  });

  it("sem seleção, põe o par e o cursor no meio", () => {
    expect(applyFormat("oi ", 3, 3, "strike")).toEqual({ text: "oi ~~", start: 4, end: 4 });
  });

  it("lista, numerada e citação valem por linha e alternam", () => {
    expect(applyFormat("pão\nleite", 0, 9, "list").text).toBe("- pão\n- leite");
    expect(applyFormat("- pão\n- leite", 0, 13, "list").text).toBe("pão\nleite");
    expect(applyFormat("a\n\nb", 0, 4, "numbered").text).toBe("1. a\n\n2. b");
    expect(applyFormat("título\ncitar isto", 8, 10, "quote").text).toBe("título\n> citar isto");
  });

  it("atalhos do app oficial", () => {
    const k = (key: string, shift = false) => formatForKey({ key, ctrlKey: true, shiftKey: shift, altKey: false });
    expect(k("b")).toBe("bold");
    expect(k("I")).toBe("italic");
    expect(k("X", true)).toBe("strike");
    expect(k("M", true)).toBeNull();
    expect(k("c")).toBeNull();
    expect(formatForKey({ key: "b", ctrlKey: false, shiftKey: false, altKey: false })).toBeNull();
  });
});
