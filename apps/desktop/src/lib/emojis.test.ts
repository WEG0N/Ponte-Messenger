import { beforeEach, describe, expect, it } from "vitest";
import { EMOJI_CATEGORIES, fold, insertAt, recentEmojis, rememberEmoji, searchEmojis } from "./emojis";

describe("emojis", () => {
  beforeEach(() => localStorage.removeItem("ponte.emojiRecentes"));

  it("busca em português e inglês, sem acento", () => {
    expect(searchEmojis("coração")).toContain("❤️");
    expect(searchEmojis("heart")).toContain("❤️");
    expect(searchEmojis("fogo")).toEqual(["🔥"]);
    expect(searchEmojis("coracao verde")).toEqual(["💚"]);
    expect(searchEmojis("   ")).toEqual([]);
    expect(fold("Ação")).toBe("acao");
  });

  it("categorias sem repetir emoji", () => {
    const all = EMOJI_CATEGORIES.flatMap((c) => c.list.map(([e]) => e));
    expect(new Set(all).size).toBe(all.length);
    expect(all.length).toBeGreaterThan(200);
  });

  it("recentes no começo, sem repetir", () => {
    rememberEmoji("👍");
    rememberEmoji("😂");
    expect(rememberEmoji("👍")).toEqual(["👍", "😂"]);
    expect(recentEmojis()).toEqual(["👍", "😂"]);
  });

  it("insere no cursor", () => {
    expect(insertAt("oi tudo", 2, "👋")).toEqual({ text: "oi👋 tudo", caret: 2 + "👋".length });
    expect(insertAt("x", 99, "🔥").text).toBe("x🔥");
  });
});
