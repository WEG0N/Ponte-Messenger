import { describe, expect, it } from "vitest";
import { replaceEmojiShortcut } from "./emojiReplace";

describe("trocar texto por emoji", () => {
  it("troca o atalho depois do espaço", () => {
    expect(replaceEmojiShortcut("oi :) ", 6)).toEqual({ text: "oi 🙂 ", caret: 3 + "🙂".length + 1 });
    expect(replaceEmojiShortcut("<3\n", 3)?.text).toBe("❤️\n");
  });

  it("não troca colado em palavra, nem sem espaço, nem em links", () => {
    expect(replaceEmojiShortcut("a:) ", 4)).toBeNull();
    expect(replaceEmojiShortcut("oi :)", 5)).toBeNull();
    expect(replaceEmojiShortcut("https://x.com ", 14)).toBeNull();
  });
});
