import { describe, expect, it } from "vitest";
import { CHOICE_LABEL, PRIVACY_LABEL, receiptsOn, TIMER_OPTIONS } from "./privacy";

describe("privacidade", () => {
  it("tem texto para cada opção", () => {
    expect(Object.keys(PRIVACY_LABEL)).toHaveLength(7);
    expect(Object.values(CHOICE_LABEL).every((t) => t.length > 0)).toBe(true);
    expect(PRIVACY_LABEL.read_receipts).toBe("Confirmação de leitura");
  });

  it("temporizadores iguais aos do núcleo", () => {
    expect(TIMER_OPTIONS.map((t) => t.secs)).toEqual([0, 86_400, 604_800, 7_776_000]);
  });

  it("confirmação de leitura", () => {
    expect(receiptsOn("everyone")).toBe(true);
    expect(receiptsOn("nobody")).toBe(false);
  });
});
