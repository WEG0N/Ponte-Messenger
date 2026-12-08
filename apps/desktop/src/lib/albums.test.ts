import { describe, expect, it } from "vitest";
import type { MessageView } from "./ipc/bindings";
import { albumRuns } from "./albums";

const media = { kind: "image" as const, mimetype: null, file_name: null, size: 1, width: null, height: null, duration_secs: null, thumbnail: null, waveform: null, downloaded: false };

const msg = (id: string, over: Partial<MessageView> = {}): MessageView => ({
  id,
  from_me: false,
  sender_name: "Ana",
  sender: "1@s.whatsapp.net",
  ts_ms: 1,
  kind: "image",
  body: null,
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
  album: "A1",
  sender_label: null,
  card: null,
  media,
  mentions: [],
  transcript: null,
  ...over,
} as MessageView);

describe("álbuns", () => {
  it("junta itens seguidos do mesmo álbum e esconde os seguintes", () => {
    const r = albumRuns([msg("t", { album: null, kind: "text", media: null }), msg("a"), msg("b"), msg("c"), msg("d", { album: "A2" })]);
    expect(r.get(0)).toBeUndefined();
    expect(r.get(1)).toEqual({ members: [expect.objectContaining({ id: "a" }), expect.objectContaining({ id: "b" }), expect.objectContaining({ id: "c" })] });
    expect(r.get(2)).toEqual({ hidden: true });
    expect(r.get(3)).toEqual({ hidden: true });
    expect(r.get(4)).toBeUndefined();
  });

  it("um item sozinho, outro autor ou apagado quebram o álbum", () => {
    expect(albumRuns([msg("a")]).size).toBe(0);
    expect(albumRuns([msg("a"), msg("b", { sender: "2@s.whatsapp.net" })]).size).toBe(0);
    expect(albumRuns([msg("a"), msg("b", { revoked: true })]).size).toBe(0);
  });
});
