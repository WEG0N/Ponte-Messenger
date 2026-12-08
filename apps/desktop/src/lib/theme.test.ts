import { describe, expect, it } from "vitest";
import { PALETTES, resolvedTheme } from "./theme";

describe("tema", () => {
  it("sistema segue o Windows; claro e escuro são fixos", () => {
    expect(resolvedTheme("system", true)).toBe("dark");
    expect(resolvedTheme("system", false)).toBe("light");
    expect(resolvedTheme("light", true)).toBe("light");
    expect(resolvedTheme("dark", false)).toBe("dark");
  });

  it("só a Clássico usa as cores do app oficial; as outras são próprias", () => {
    const official = ["#25d366", "#00a884", "#128c7e", "#075e54", "#dcf8c6", "#1daa61", "#d9fdd3", "#f7f5f3"];
    for (const p of PALETTES.filter((x) => x.id !== "classico")) for (const c of p.swatch) expect(official).not.toContain(c.toLowerCase());
    expect(PALETTES.find((x) => x.id === "classico")?.swatch).toContain("#1daa61");
  });
});
