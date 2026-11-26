import { describe, expect, it } from "vitest";
import { centerSquare, remaining } from "./profile";

describe("perfil", () => {
  it("recorta o quadrado central", () => {
    expect(centerSquare(1000, 500)).toEqual({ sx: 250, sy: 0, size: 500 });
    expect(centerSquare(300, 900)).toEqual({ sx: 0, sy: 300, size: 300 });
    expect(centerSquare(800, 800, 2)).toEqual({ sx: 200, sy: 200, size: 400 });
    expect(centerSquare(10, 10, 0)).toEqual({ sx: 0, sy: 0, size: 10 });
  });

  it("conta caracteres como o núcleo", () => {
    expect(remaining("Bia", 25)).toBe(22);
    expect(remaining("👍👍", 25)).toBe(23);
  });
});
