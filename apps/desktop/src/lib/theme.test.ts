import { describe, expect, it } from "vitest";
import { PALETTES, resolvedTheme } from "./theme";

describe("tema", () => {
  it("sistema segue o Windows; claro e escuro são fixos", () => {
    expect(resolvedTheme("system", true)).toBe("dark");
    expect(resolvedTheme("system", false)).toBe("light");
    expect(resolvedTheme("light", true)).toBe("light");
    expect(resolvedTheme("dark", false)).toBe("dark");
  });

  it("nenhuma paleta usa os verdes do WhatsApp", () => {
    const official = ["#25d366", "#00a884", "#128c7e", "#075e54", "#dcf8c6"];
    for (const p of PALETTES) for (const c of p.swatch) expect(official).not.toContain(c.toLowerCase());
  });
});
