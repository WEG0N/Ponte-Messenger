import { beforeEach, describe, expect, it } from "vitest";
import { fold, insertAt, recentEmojis, rememberEmoji } from "./emojis";

describe("emojis", () => {
  beforeEach(() => localStorage.removeItem("ponte.emojiRecentes"));

  it("tira acentos e caixa", () => {
    expect(fold("Ação")).toBe("acao");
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
