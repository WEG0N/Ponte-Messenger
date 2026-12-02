// A faixa de versão nova: aparece mesmo quando o aviso chegou antes dela (app travado na abertura), mostra o resumo da
// versão e abre as novidades no idioma da interface.
import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const pending = {
  version: "0.1.4",
  current: "0.1.3",
  notes: "Resumo em português.\n\n- **Item** um\n\n<!-- en -->\n\nSummary in English.\n\n- **Item** one",
  date: null,
};

vi.mock("../../lib/ipc/bindings", () => {
  const commands = new Proxy({} as Record<string, unknown>, {
    get: (_, name: string) => () => Promise.resolve(name === "pendingUpdate" ? pending : null),
  });
  const events = new Proxy({} as Record<string, unknown>, { get: () => ({ listen: () => Promise.resolve(() => {}) }) });
  return { commands, events };
});

import { notesFor, summaryOf, UpdateBanner } from "./Update";

describe("faixa de versão nova", () => {
  afterEach(cleanup);
  it("pergunta ao núcleo e mostra a versão e o resumo", async () => {
    const r = render(<UpdateBanner />);
    await act(async () => {});
    expect(r.getByText("Nova versão do Ponte: 0.1.4")).toBeTruthy();
    expect(r.getByText("Resumo em português.")).toBeTruthy();
    fireEvent.click(r.getByText("O que mudou"));
    expect(r.getByText("Item")).toBeTruthy();
    fireEvent.click(r.getByText("Depois"));
    expect(r.queryByText("Nova versão do Ponte: 0.1.4")).toBeNull();
  });
  it("separa as notas por idioma", () => {
    expect(notesFor(pending.notes, "en")).toBe("Summary in English.\n\n- **Item** one");
    expect(summaryOf(notesFor(pending.notes, "pt"))).toBe("Resumo em português.");
    expect(notesFor(null, "pt")).toBe("");
  });
});
