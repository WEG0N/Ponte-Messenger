// Rodada 0.1.13: busca da tela inicial das configurações.
import { describe, expect, it } from "vitest";
import { fold, matchPages } from "../features/settings/Settings";

const list = [
  { id: "notifications" as const, icon: "bell" as const, title: "Notificações", hint: "Mensagens, grupos, chamadas, sons", words: "avisos silenciar" },
  { id: "storage" as const, icon: "storage" as const, title: "Armazenamento", hint: "Mídia neste computador", words: "arquivos disco" },
];

describe("busca nas configurações", () => {
  it("ignora acentos e maiúsculas", () => {
    expect(fold("NotificAÇÕES")).toBe("notificacoes");
    expect(matchPages(list, "notificacoes").map((p) => p.id)).toEqual(["notifications"]);
  });
  it("acha pelo resumo e pelos termos extras", () => {
    expect(matchPages(list, "mídia").map((p) => p.id)).toEqual(["storage"]);
    expect(matchPages(list, "silenciar").map((p) => p.id)).toEqual(["notifications"]);
  });
  it("sem busca mostra tudo; sem acerto, nada", () => {
    expect(matchPages(list, "  ")).toHaveLength(2);
    expect(matchPages(list, "xyz")).toHaveLength(0);
  });
});
