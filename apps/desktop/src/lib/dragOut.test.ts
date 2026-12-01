import { describe, expect, it } from "vitest";
import { DRAG_THRESHOLD, passedThreshold } from "./dragOut";

describe("arrastar para fora", () => {
  it("só vira arrasto depois de andar o limite", () => {
    const o = { x: 10, y: 10 };
    expect(passedThreshold(o, 10, 10)).toBe(false);
    expect(passedThreshold(o, 10 + DRAG_THRESHOLD - 1, 10)).toBe(false);
    expect(passedThreshold(o, 10 + DRAG_THRESHOLD, 10)).toBe(true);
    expect(passedThreshold(o, 4, 4)).toBe(true);
  });
});
