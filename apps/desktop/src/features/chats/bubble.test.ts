import { describe, expect, it } from "vitest";
import type { MessageView } from "../../lib/ipc/bindings";
import { availableActions } from "./Bubble";

const base: MessageView = {
  id: "X",
  from_me: true,
  sender_name: null,
  ts_ms: 1_000_000,
  kind: "text",
  body: "oi",
  placeholder: null,
  status: "sent",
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

describe("ações da mensagem", () => {
  it("admin do grupo apaga para todos a mensagem de outra pessoa; dados da mensagem só nas próprias em grupo", () => {
    const theirs = { ...base, from_me: false, status: null };
    expect(availableActions(theirs, 1_000_000, { group: true, groupAdmin: true }).revoke).toBe(true);
    expect(availableActions(theirs, 1_000_000, { group: true }).revoke).toBe(false);
    expect(availableActions(base, 1_000_000, { group: true }).info).toBe(true);
    expect(availableActions(base, 1_000_000).info).toBe(false);
    expect(availableActions(theirs, 1_000_000, { group: true }).info).toBe(false);
  });

  it("editar só nos 15 minutos, apagar para todos só em 2 dias, e só as próprias", () => {
    expect(availableActions(base, 1_000_000 + 60_000).edit).toBe(true);
    expect(availableActions(base, 1_000_000 + 16 * 60_000).edit).toBe(false);
    expect(availableActions(base, 1_000_000 + 47 * 3_600_000).revoke).toBe(true);
    expect(availableActions(base, 1_000_000 + 49 * 3_600_000).revoke).toBe(false);
    const theirs = { ...base, from_me: false, status: null };
    expect(availableActions(theirs, 1_000_000).edit).toBe(false);
    expect(availableActions(theirs, 1_000_000).revoke).toBe(false);
    expect(availableActions(theirs, 1_000_000).react).toBe(true);
  });

  it("pendente ou apagada não aceita interação", () => {
    const pending = { ...base, status: "pending" as const };
    expect(availableActions(pending, 1_000_000)).toMatchObject({ react: false, reply: false, edit: false, star: false });
    const gone = { ...base, revoked: true, body: null };
    expect(availableActions(gone, 1_000_000)).toMatchObject({ react: false, reply: false, copy: false, revoke: false });
  });
});
