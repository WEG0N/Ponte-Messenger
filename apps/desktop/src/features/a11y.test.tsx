// Acessibilidade (Fase 12): telas reais montadas com o núcleo simulado por funções vazias. Todo botão, campo e
// diálogo precisa de um nome que o leitor de tela anuncie.
import { act, render } from "@testing-library/react";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { ActiveCall, LockState } from "../lib/ipc/bindings";

const call: ActiveCall = {
  call_id: "C1",
  peer: "1-2@g.us",
  name: "Família",
  from_me: true,
  video: true,
  phase: { kind: "live" },
  muted: false,
  live_since: 1,
  echo_delay_ms: 0,
  camera_on: true,
  peer_video: true,
  peer_wants_video: false,
  group: "1-2@g.us",
  participants: [{ jid: "5511900000002@s.whatsapp.net", name: "Bia", state: "ringing", hand: true, speaking: true, sharing: false, reaction: "👍", reaction_at: Date.now() }],
  feeds: [{ id: 0, jid: "5511900000002@s.whatsapp.net" }],
  screen_on: false,
  hand_raised: false,
  link: "https://call.whatsapp.com/audio/x",
  admin: true,
  approval: true,
  waiting: [{ jid: "5511900000003@s.whatsapp.net", name: "Caio", state: "waiting", hand: false, speaking: false, sharing: false, reaction: null, reaction_at: null }],
  awaiting_admission: false,
};

vi.mock("../lib/ipc/bindings", () => {
  const ok = (v: unknown = null) => () => Promise.resolve(v);
  const commands = new Proxy({} as Record<string, unknown>, {
    get: (_, name: string) => (name === "currentCall" ? ok(call) : ok(null)),
  });
  const events = new Proxy({} as Record<string, unknown>, {
    get: () => ({ listen: () => Promise.resolve(() => {}) }),
  });
  return { commands, events };
});

/** Elementos interativos sem nome acessível. */
function unnamed(root: HTMLElement): string[] {
  const out: string[] = [];
  root.querySelectorAll<HTMLElement>("button, input, select, textarea, [role='dialog']").forEach((el) => {
    if (el instanceof HTMLInputElement && el.type === "hidden") return;
    if (el instanceof HTMLInputElement && el.type === "file" && el.classList.contains("hidden")) return;
    const labelled =
      el.getAttribute("aria-label") ||
      el.getAttribute("aria-labelledby") ||
      el.getAttribute("title") ||
      (el.id && root.querySelector(`label[for="${el.id}"]`)) ||
      el.closest("label") ||
      (el.tagName === "BUTTON" && el.textContent?.trim()) ||
      el.getAttribute("placeholder");
    if (!labelled) out.push(el.outerHTML.slice(0, 120));
  });
  return out;
}

beforeAll(() => {
  // O jsdom não tem `matchMedia` nem `IntersectionObserver`.
  (globalThis as { IntersectionObserver?: unknown }).IntersectionObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
  window.matchMedia ??= (() => ({ matches: false, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia;
});

describe("acessibilidade", () => {
  it("janela de chamada em grupo com vídeo, sala de espera e reações", async () => {
    const { CallOverlay } = await import("./calls/CallOverlay");
    const { container } = render(<CallOverlay />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(container.querySelector("[role='dialog']")).not.toBeNull();
    expect(unnamed(container)).toEqual([]);
  });

  it("tela de desbloqueio", async () => {
    const { LockScreen } = await import("./lock/LockScreen");
    const state: LockState = { mode: "password", locked: true, idle_minutes: 0, hello_available: true, wait_ms: 0 };
    const { container } = render(<LockScreen state={state} />);
    expect(container.querySelector("input[type='password']")).not.toBeNull();
    expect(unnamed(container)).toEqual([]);
  });

  it("lista de atalhos", async () => {
    const { ShortcutsDialog } = await import("./shortcuts/ShortcutsDialog");
    const { container } = render(<ShortcutsDialog onClose={() => {}} />);
    expect(container.querySelectorAll("kbd").length).toBeGreaterThan(10);
    expect(unnamed(container)).toEqual([]);
  });
});
