import { describe, expect, it } from "vitest";
import { connectionLabel, engineLabel } from "./status";

describe("connectionLabel", () => {
  it("cobre todos os estados com texto em pt-BR", () => {
    expect(connectionLabel({ kind: "connected" })).toEqual({ text: "Conectado", tone: "ok" });
    expect(connectionLabel({ kind: "not_linked" }).tone).toBe("muted");
    expect(connectionLabel({ kind: "disconnected", retry_in_secs: 5 }).text).toContain("5 s");
    expect(connectionLabel({ kind: "disconnected", retry_in_secs: null }).text).toBe("Desconectado");
    expect(connectionLabel({ kind: "logged_out" }).tone).toBe("danger");
  });
});

describe("engineLabel", () => {
  it("deixa explícito quando o motor é simulado", () => {
    expect(engineLabel("simulated")).toMatch(/Simulado/);
    expect(engineLabel("none")).toMatch(/Fase 3/);
  });
});
