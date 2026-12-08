import { describe, expect, it } from "vitest";
import type { MessageView, StatusItem, StatusPerson } from "./ipc/bindings";
import { argbToCss, itemDurationMs, splitPeople, startIndex } from "./statusLook";

const msg = (over: Partial<MessageView> = {}): MessageView => ({
  id: "S",
  from_me: false,
  sender_name: null,
  sender: "1@s.whatsapp.net",
  ts_ms: 1,
  kind: "text",
  body: "oi",
  placeholder: null,
  status: null,
  failed: false,
  quoted: null,
  media: null,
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
  transcript: null,
  ...over,
});
const item = (viewed: boolean, over: Partial<MessageView> = {}): StatusItem => ({ message: msg(over), viewed, background: null, font: null });
const person = (jid: string, all_viewed: boolean, muted: boolean): StatusPerson => ({ jid, name: jid, items: [], all_viewed, muted, last_ms: 1 });

describe("status", () => {
  it("converte a cor ARGB e usa a padrão sem cor", () => {
    expect(argbToCss(0xff2f7d4f)).toBe("#2f7d4f");
    expect(argbToCss(0x0000ff)).toBe("#0000ff");
    expect(argbToCss(null)).toBe("#2f7d4f");
  });

  it("dura 6 s, mais para texto longo, e a duração do vídeo", () => {
    expect(itemDurationMs(item(false))).toBe(6000);
    expect(itemDurationMs(item(false, { body: "x".repeat(320) }))).toBe(12000);
    expect(itemDurationMs(item(false, { kind: "video", media: { kind: "video", mimetype: null, file_name: null, size: 1, width: null, height: null, duration_secs: 12, thumbnail: null, waveform: null, downloaded: false } }))).toBe(12000);
    // Voz: o tempo do áudio (até 1 minuto).
    expect(itemDurationMs(item(false, { kind: "voice_note", media: { kind: "voice_note", mimetype: null, file_name: null, size: 1, width: null, height: null, duration_secs: 42, thumbnail: null, waveform: null, downloaded: false } }))).toBe(42000);
  });

  it("separa recentes, vistos e silenciados e começa no primeiro não visto", () => {
    const s = splitPeople({ mine: [], people: [person("a", false, false), person("b", true, false), person("c", false, true)] });
    expect([s.recent.map((p) => p.jid), s.viewed.map((p) => p.jid), s.muted.map((p) => p.jid)]).toEqual([["a"], ["b"], ["c"]]);
    expect(startIndex([item(true), item(false), item(false)])).toBe(1);
    expect(startIndex([item(true)])).toBe(0);
  });
});
