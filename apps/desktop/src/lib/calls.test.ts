import { describe, expect, it } from "vitest";
import type { ActiveCall, CallView } from "./ipc/bindings";
import { formatDuration, outcomeLabel, participantLabel, phaseLabel } from "./calls";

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
    const p = (state: string) => participantLabel({ jid: "x", name: "Ana", state });
    expect(p("connected")).toBe("na chamada");
    expect(p("ringing")).toBe("tocando");
    expect(p("")).toBe("tocando");
    expect(p("left")).toBe("saiu");
  });

  it("descreve o histórico", () => {
    expect(outcomeLabel(view())).toEqual({ text: "Perdida", missed: true });
    expect(outcomeLabel(view({ outcome: "answered", duration_secs: 125 })).text).toBe("2:05");
    expect(outcomeLabel(view({ outcome: "declined", from_me: true }))).toEqual({ text: "Recusada pelo contato", missed: false });
  });
});
