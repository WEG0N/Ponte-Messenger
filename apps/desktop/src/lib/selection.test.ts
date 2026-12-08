import { describe, expect, it } from "vitest";
import type { MessageView } from "./ipc/bindings";
import { formatMessageTime } from "./format";
import { canForwardAll, copyText, inOrder, starTarget } from "./selection";

const base: MessageView = {
  id: "A",
  from_me: false,
  sender_name: "Ana",
  ts_ms: 1_000_000,
  kind: "text",
  body: "oi",
  placeholder: null,
  status: null,
  failed: false,
  quoted: null,
  reactions: [],
  edited: false,
  revoked: false,
  starred: false,
  forwarded: false,
  forwarded_many: false,
  view_once: false,
  gif: false,
  round: false,
  sticker_audio: false,
  album: null,
  sender_label: null,
  card: null,
  mentions: [],
  sender: null,
  transcript: null,
};

describe("seleção múltipla", () => {
  const a = base;
  const b: MessageView = { ...base, id: "B", from_me: true, sender_name: null, body: null, kind: "image", placeholder: "Foto", starred: true };
  const gone: MessageView = { ...base, id: "C", revoked: true };

  it("mantém a ordem da conversa", () => {
    expect(inOrder([a, b, gone], new Set(["B", "A"])).map((m) => m.id)).toEqual(["A", "B"]);
  });

  it("copia com hora e autor, sem as apagadas", () => {
    const time = formatMessageTime(base.ts_ms);
    expect(copyText([a, b, gone], "Contato")).toBe(`[${time}] Ana: oi\n[${time}] Você: Foto`);
  });

  it("favorita todas, ou desfavorita se todas já são", () => {
    expect(starTarget([a, b])).toBe(true);
    expect(starTarget([b])).toBe(false);
  });

  it("não encaminha apagadas", () => {
    expect(canForwardAll([a, { ...a, id: "D", from_me: true }])).toBe(true);
    expect(canForwardAll([a, { ...b, media: null }])).toBe(false);
    expect(canForwardAll([a, gone])).toBe(false);
    expect(canForwardAll([])).toBe(false);
  });
});
