// Painel de quem reagiu: todas e por emoji, com a reação desta conta primeiro e removível com um clique.
import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../../lib/ipc/bindings", () => {
  const list = [
    { jid: "me", name: "Você", emoji: "👍", mine: true },
    { jid: "5500900000002@s.whatsapp.net", name: "Bia", emoji: "❤️", mine: false },
    { jid: "5500900000003@s.whatsapp.net", name: "Caio", emoji: "👍", mine: false },
  ];
  const commands = new Proxy({} as Record<string, unknown>, {
    get: (_, name: string) => () => Promise.resolve(name === "messageReactions" ? list : null),
  });
  const events = new Proxy({} as Record<string, unknown>, { get: () => ({ listen: () => Promise.resolve(() => {}) }) });
  return { commands, events };
});

(globalThis as { IntersectionObserver?: unknown }).IntersectionObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

import { ReactionsPanel } from "./ReactionsPanel";

describe("quem reagiu", () => {
  afterEach(cleanup);
  it("lista todos, filtra por emoji e tira a minha", async () => {
    const remove = vi.fn();
    const close = vi.fn();
    const r = render(
      <ReactionsPanel chat="g@g.us" id="M1" anchor={new DOMRect(10, 10, 100, 20)} alignRight={false} version="x" onRemoveMine={remove} onClose={close} />,
    );
    await act(async () => {});
    expect(r.getByText("Bia")).toBeTruthy();
    expect(r.getByText("Caio")).toBeTruthy();
    fireEvent.click(r.getByRole("tab", { name: "❤️ 1 reação" }));
    expect(r.queryByText("Caio")).toBeNull();
    fireEvent.click(r.getByRole("tab", { name: /Todas/ }));
    fireEvent.click(r.getByText("Clique para remover"));
    expect(remove).toHaveBeenCalledTimes(1);
    expect(close).toHaveBeenCalled();
  });
});
