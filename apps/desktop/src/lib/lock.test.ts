import { describe, expect, it } from "vitest";
import { IDLE_OPTIONS, idleExpired } from "./lock";

describe("bloqueio do app", () => {
  it("trava depois do tempo sem uso", () => {
    expect(idleExpired(0, 4 * 60_000, 5)).toBe(false);
    expect(idleExpired(0, 5 * 60_000, 5)).toBe(true);
    expect(idleExpired(0, 10 ** 9, 0)).toBe(false);
  });

  it("opções iguais às do núcleo", () => {
    expect(IDLE_OPTIONS.map((o) => o.min)).toEqual([0, 1, 5, 15, 60]);
  });
});
