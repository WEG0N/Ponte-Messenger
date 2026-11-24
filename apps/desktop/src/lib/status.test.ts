import { describe, expect, it } from "vitest";
import { connectionLabel, engineLabel, formatDuration, isPlausiblePhone } from "./status";

describe("connectionLabel", () => {
  it("cobre todos os estados com texto em pt-BR", () => {
    expect(connectionLabel({ kind: "connected" })).toEqual({ text: "Conectado", tone: "ok" });
    expect(connectionLabel({ kind: "not_linked" }).tone).toBe("muted");
    expect(connectionLabel({ kind: "disconnected", retry_in_secs: 5 }).text).toContain("5 s");
    expect(connectionLabel({ kind: "disconnected", retry_in_secs: null }).text).toContain("tentando");
    expect(connectionLabel({ kind: "logged_out" }).tone).toBe("danger");
    expect(connectionLabel({ kind: "replaced" }).text).toMatch(/outro lugar/);
    expect(connectionLabel({ kind: "client_outdated" }).tone).toBe("danger");
    expect(connectionLabel({ kind: "temporarily_banned", retry_in_secs: 60 }).text).toMatch(/restrita/);
  });
});

describe("engineLabel", () => {
  it("deixa explícito quando o motor é simulado", () => {
    expect(engineLabel("simulated")).toMatch(/Simulado/);
    expect(engineLabel("real")).toBe("WhatsApp");
  });
});

describe("formatDuration", () => {
  it("formata segundos, minutos e horas", () => {
    expect(formatDuration(35)).toBe("35 s");
    expect(formatDuration(250)).toBe("4 min 10 s");
    expect(formatDuration(7500)).toBe("2 h 05 min");
    expect(formatDuration(-3)).toBe("0 s");
  });
});

describe("isPlausiblePhone", () => {
  it("aceita E.164 com separadores e recusa o resto", () => {
    expect(isPlausiblePhone("+55 (11) 99999-0000")).toBe(true);
    expect(isPlausiblePhone("5511999990000")).toBe(true);
    expect(isPlausiblePhone("123")).toBe(false);
    expect(isPlausiblePhone("55 11 9999a-0000")).toBe(false);
  });
});
