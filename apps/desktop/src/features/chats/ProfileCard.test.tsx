// O cartão de perfil fica dentro da linha da conversa: fechar ou usar um botão não pode abrir a conversa por baixo.
import { cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ChatSummary } from "../../lib/ipc/bindings";

vi.mock("../../lib/ipc/bindings", () => {
  const commands = new Proxy({} as Record<string, unknown>, { get: () => () => Promise.resolve(null) });
  const events = new Proxy({} as Record<string, unknown>, { get: () => ({ listen: () => Promise.resolve(() => {}) }) });
  return { commands, events };
});

import { ProfileCard } from "./ProfileCard";

// O jsdom não tem `IntersectionObserver` (a foto espera aparecer na tela para carregar).
(globalThis as { IntersectionObserver?: unknown }).IntersectionObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

const chat: ChatSummary = {
  jid: "5500900000039@s.whatsapp.net",
  kind: "direct",
  title: "Pessoa Fictícia",
  last_message: null,
  last_activity_ms: null,
  unread: 0,
  marked_unread: false,
  pinned: false,
  archived: false,
  muted_until_ms: null,
  favorite: false,
  locked: false,
};

function mount() {
  const row = vi.fn();
  const close = vi.fn();
  const open = vi.fn();
  const r = render(
    <div role="button" tabIndex={0} onClick={row} onKeyDown={(e) => e.key === "Enter" && row()}>
      <ProfileCard chat={chat} at={{ x: 10, y: 10 }} onOpen={open} onClose={close} onError={() => {}} />
    </div>,
  );
  return { r, row, close, open };
}

describe("cartão de perfil", () => {
  afterEach(cleanup);
  it("clicar fora fecha sem abrir a conversa", () => {
    const { r, row, close } = mount();
    fireEvent.click(r.getByRole("dialog").parentElement!);
    expect(close).toHaveBeenCalledTimes(1);
    expect(row).not.toHaveBeenCalled();
  });
  it("Enter num botão e Esc não chegam à linha", () => {
    const { r, row, close } = mount();
    fireEvent.keyDown(r.getByText("Voz"), { key: "Enter" });
    expect(row).not.toHaveBeenCalled();
    fireEvent.keyDown(r.getByText("Voz"), { key: "Escape" });
    expect(close).toHaveBeenCalled();
    expect(row).not.toHaveBeenCalled();
  });
  it("Mensagem abre a conversa uma vez", () => {
    const { r, row, open } = mount();
    fireEvent.click(r.getByText("Mensagem"));
    expect(open).toHaveBeenCalledTimes(1);
    expect(row).not.toHaveBeenCalled();
  });
});
