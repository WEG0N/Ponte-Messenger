import { describe, expect, it } from "vitest";
import { canShow, EMOJI_CATEGORIES, searchEmojis, withTone } from "./emojiCatalog";

describe("catálogo de emojis", () => {
  it("tem todos os emojis do padrão, sem repetir", () => {
    const all = EMOJI_CATEGORIES.flatMap((c) => c.list.map(([e]) => e));
    expect(new Set(all).size).toBe(all.length);
    expect(all.length).toBeGreaterThan(1800);
    expect(EMOJI_CATEGORIES.map((c) => c.id)).toEqual([
      "smileys", "people", "nature", "food", "travel", "activities", "objects", "symbols", "flags",
    ]);
  });

  it("busca em português e inglês, sem acento, com o nome exato primeiro", () => {
    expect(searchEmojis("fogo")[0]).toBe("🔥");
    expect(searchEmojis("coração verde")[0]).toBe("💚");
    expect(searchEmojis("coracao")).toContain("❤️");
    expect(searchEmojis("heart")).toContain("❤️");
    expect(searchEmojis("joia")).toContain("👍");
    expect(searchEmojis("   ")).toEqual([]);
  });

  it("aplica o tom de pele só em quem tem", () => {
    expect(withTone("👍", 0)).toBe("👍");
    expect(withTone("👍", 1)).toBe("👍🏻");
    expect(withTone("👍", 5)).toBe("👍🏿");
    expect(withTone("🔥", 3)).toBe("🔥");
  });

  it("sem canvas (testes), considera que todo emoji aparece", () => {
    expect(canShow("😀")).toBe(true);
  });
});
