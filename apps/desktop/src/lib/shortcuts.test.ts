import { describe, expect, it } from "vitest";
import { actionFor, arrowStep, neighbor, nextZoom, SHORTCUTS } from "./shortcuts";

const k = (key: string, over: Partial<{ ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }> = {}) => ({
  key,
  ctrlKey: true,
  shiftKey: false,
  altKey: false,
  ...over,
});

describe("atalhos", () => {
  it("cada tecla leva a uma ação só", () => {
    expect(actionFor(k("f"))).toBe("search");
    expect(actionFor(k("F"))).toBe("search");
    expect(actionFor(k("u", { shiftKey: true }))).toBe("mark-unread");
    expect(actionFor(k("u"))).toBeNull();
    expect(actionFor(k("Tab"))).toBe("next-chat");
    expect(actionFor(k("Tab", { shiftKey: true }))).toBe("prev-chat");
    expect(actionFor(k("f", { ctrlKey: false }))).toBeNull();
    expect(actionFor(k("f", { altKey: true }))).toBeNull();
    expect(actionFor(k("+"))).toBe("zoom-in");
    const keys = SHORTCUTS.map((s) => s.keys);
    expect(new Set(keys).size).toBe(keys.length);
  });

  it("próxima e anterior dão a volta", () => {
    const l = ["a", "b", "c"];
    expect(neighbor(l, "a", 1)).toBe("b");
    expect(neighbor(l, "c", 1)).toBe("a");
    expect(neighbor(l, "a", -1)).toBe("c");
    expect(neighbor(l, null, 1)).toBe("a");
    expect(neighbor(l, "x", -1)).toBe("c");
    expect(neighbor([], "a", 1)).toBeNull();
  });

  it("zoom anda pelas opções", () => {
    const o = [80, 90, 100, 110, 125, 150];
    expect(nextZoom(o, 100, 1)).toBe(110);
    expect(nextZoom(o, 150, 1)).toBe(150);
    expect(nextZoom(o, 100, -1)).toBe(90);
    expect(nextZoom(o, 80, -1)).toBe(80);
  });

  it("setas param nas pontas", () => {
    expect(arrowStep(3, -1, 1)).toBe(0);
    expect(arrowStep(3, -1, -1)).toBe(2);
    expect(arrowStep(3, 2, 1)).toBe(2);
    expect(arrowStep(3, 0, -1)).toBe(0);
    expect(arrowStep(3, 1, 1)).toBe(2);
    expect(arrowStep(0, 0, 1)).toBeNull();
  });
});
