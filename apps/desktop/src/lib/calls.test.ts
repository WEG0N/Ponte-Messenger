import { describe, expect, it } from "vitest";
import type { ActiveCall, CallParticipant, CallView } from "./ipc/bindings";
import { feedName, formatDuration, isGroupCall, outcomeLabel, participantLabel, phaseLabel, qualityInfo, visibleReaction } from "./calls";

const call = (over: Partial<ActiveCall> = {}): ActiveCall => ({
  call_id: "C1",
  peer: "5511900000001@s.whatsapp.net",
  name: "Ana",
  from_me: true,
  video: false,
  phase: { kind: "ringing" },
  muted: false,
  live_since: null,
  echo_delay_ms: 0,
  camera_on: false,
  peer_video: false,
  peer_wants_video: false,
  group: null,
  participants: [],
  feeds: [],
  screen_on: false,
  hand_raised: false,
  link: null,
  admin: false,
  approval: false,
  waiting: [],
  awaiting_admission: false,
  quality: null,
  ...over,
});

const person = (over: Partial<CallParticipant> = {}): CallParticipant => ({
  jid: "5511900000002@s.whatsapp.net",
  name: "Bia",
  state: "connected",
  hand: false,
  speaking: false,
  sharing: false,
  reaction: null,
  reaction_at: null,
  ...over,
});

const view = (over: Partial<CallView> = {}): CallView => ({
  id: "C1",
  peer: "x",
  name: "Ana",
  from_me: false,
  video: false,
  group: null,
  started_ms: 1,
  duration_secs: 0,
  outcome: "missed",
  ...over,
});

describe("chamadas", () => {
  it("formata a duração", () => {
    expect(formatDuration(65)).toBe("1:05");
    expect(formatDuration(3723)).toBe("1:02:03");
    expect(formatDuration(-3)).toBe("0:00");
  });

  it("descreve o estado da chamada", () => {
    expect(phaseLabel(call(), 0)).toBe("Chamando…");
    expect(phaseLabel(call({ from_me: false }), 0)).toBe("Chamada de voz recebida");
    expect(phaseLabel(call({ phase: { kind: "live" }, live_since: 1_000 }), 66_000)).toBe("1:05");
    expect(phaseLabel(call({ phase: { kind: "ended", reason: "declined" } }), 0)).toBe("Chamada recusada");
    expect(phaseLabel(call({ from_me: false, video: true, group: "1-2@g.us" }), 0)).toBe("Chamada de voz em grupo recebida");
    expect(phaseLabel(call({ from_me: false, video: true }), 0)).toBe("Chamada de vídeo recebida");
  });

  it("descreve os participantes em grupo", () => {
    const p = (state: string) => participantLabel(person({ state }));
    expect(p("connected")).toBe("na chamada");
    expect(p("ringing")).toBe("tocando");
    expect(p("")).toBe("tocando");
    expect(p("left")).toBe("saiu");
  });

  it("reações somem depois de alguns segundos", () => {
    const p = person({ reaction: "👍", reaction_at: 1_000 });
    expect(visibleReaction(p, 2_000)).toBe("👍");
    expect(visibleReaction(p, 5_001)).toBeNull();
    expect(visibleReaction(person(), 2_000)).toBeNull();
  });

  it("nomeia os vídeos e reconhece chamadas em grupo", () => {
    const c = call({ group: "1-2@g.us", participants: [person()] });
    expect(feedName(c, "5511900000002@s.whatsapp.net")).toBe("Bia");
    expect(feedName(c, "5511900000009@s.whatsapp.net")).toBe("5511900000009");
    expect(feedName(call(), null)).toBe("Ana");
    expect(isGroupCall(c)).toBe(true);
    expect(isGroupCall(call({ link: "https://call.whatsapp.com/voice/x" }))).toBe(true);
    expect(isGroupCall(call())).toBe(false);
    expect(phaseLabel(call({ phase: { kind: "connecting" }, awaiting_admission: true }), 0)).toBe("Aguardando aprovação…");
  });

  it("mostra a qualidade só durante a chamada", () => {
    expect(qualityInfo(call({ quality: "poor" }))).toBeNull();
    expect(qualityInfo(call({ phase: { kind: "live" } }))).toBeNull();
    expect(qualityInfo(call({ phase: { kind: "live" }, quality: "good" }))).toMatchObject({ bars: 3, label: "Conexão boa" });
    expect(qualityInfo(call({ phase: { kind: "live" }, quality: "unstable" }))?.bars).toBe(2);
    expect(qualityInfo(call({ phase: { kind: "live" }, quality: "poor" }))?.label).toBe("Conexão ruim");
  });

  it("descreve o histórico", () => {
    expect(outcomeLabel(view())).toEqual({ text: "Perdida", missed: true });
    expect(outcomeLabel(view({ outcome: "answered", duration_secs: 125 })).text).toBe("2:05");
    expect(outcomeLabel(view({ outcome: "declined", from_me: true }))).toEqual({ text: "Recusada pelo contato", missed: false });
  });
});
