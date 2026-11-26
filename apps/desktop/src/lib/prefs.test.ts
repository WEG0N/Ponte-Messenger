import { describe, expect, it } from "vitest";
import { sendsOnKey, ZOOM_OPTIONS } from "./prefs";

const key = (k: string, over: Partial<{ shiftKey: boolean; ctrlKey: boolean; composing: boolean }> = {}) => ({
  key: k,
  shiftKey: false,
  ctrlKey: false,
  composing: false,
  ...over,
});

describe("preferências", () => {
  it("Enter envia", () => {
    expect(sendsOnKey(true, key("Enter"))).toBe(true);
    expect(sendsOnKey(true, key("Enter", { shiftKey: true }))).toBe(false);
    expect(sendsOnKey(true, key("Enter", { composing: true }))).toBe(false);
    expect(sendsOnKey(true, key("a"))).toBe(false);
  });

  it("sem Enter envia, é Ctrl+Enter", () => {
    expect(sendsOnKey(false, key("Enter"))).toBe(false);
    expect(sendsOnKey(false, key("Enter", { ctrlKey: true }))).toBe(true);
  });

  it("zoom dentro da faixa do núcleo", () => {
    expect(Math.min(...ZOOM_OPTIONS)).toBeGreaterThanOrEqual(80);
    expect(Math.max(...ZOOM_OPTIONS)).toBeLessThanOrEqual(150);
  });
});
