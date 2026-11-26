import { describe, expect, it } from "vitest";
import { firstLink } from "./gallery";

describe("galeria", () => {
  it("acha o primeiro link", () => {
    expect(firstLink("veja https://exemplo.org/a?b=1.")).toBe("https://exemplo.org/a?b=1");
    expect(firstLink("site www.exemplo.com.br, ok")).toBe("https://www.exemplo.com.br");
    expect(firstLink("(http://x.io)")).toBe("http://x.io");
    expect(firstLink("sem link")).toBeNull();
  });
});
