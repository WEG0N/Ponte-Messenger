// Vinculação: depois que os QR acabam, a tela recarregada mostra "Gerar novo QR" em vez de ficar em "Gerando o QR…".
import { act, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

const state = { exhausted: false };

vi.mock("../../lib/ipc/bindings", () => {
  const ok = (v: unknown = null) => () => Promise.resolve(v);
  const commands = new Proxy({} as Record<string, unknown>, {
    get: (_, name: string) => (name === "pairingQrExhausted" ? () => Promise.resolve(state.exhausted) : ok(null)),
  });
  const events = new Proxy({} as Record<string, unknown>, {
    get: () => ({ listen: () => Promise.resolve(() => {}) }),
  });
  return { commands, events };
});

import { Pairing } from "./Pairing";

async function mount() {
  const r = render(<Pairing deviceName="Ponte Messenger (Windows)" />);
  await act(async () => {});
  return r;
}

describe("Pairing", () => {
  it("QR esgotado antes de a tela abrir: oferece gerar um novo", async () => {
    state.exhausted = true;
    const r = await mount();
    expect(r.getByRole("button", { name: /Gerar novo QR/ })).toBeTruthy();
    expect(r.queryByText("Gerando o QR…")).toBeNull();
    r.unmount();
  });

  it("vinculação em andamento: espera o QR", async () => {
    state.exhausted = false;
    const r = await mount();
    expect(r.getByText("Gerando o QR…")).toBeTruthy();
    expect(r.queryByRole("button", { name: /Gerar novo QR/ })).toBeNull();
    r.unmount();
  });
});
