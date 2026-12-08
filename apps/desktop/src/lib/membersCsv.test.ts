import { describe, expect, it } from "vitest";
import { membersCsv } from "./membersCsv";

const labels = { name: "Nome", phone: "Telefone", role: "Papel", admin: "Admin", creator: "Criador", member: "Participante", you: "você" };

describe("participantes em planilha", () => {
  it("gera CSV para o Excel, com você primeiro e o resto em ordem", () => {
    const csv = membersCsv(
      [
        { name: "Bia", phone: "+55 11 90000-0002", role: "admin", me: false },
        { name: "Ana", phone: null, role: "member", me: false },
        { name: "João", phone: "+55 11 99999-9999", role: "super_admin", me: true },
      ],
      labels,
    );
    expect(csv.charCodeAt(0) === 0xfeff).toBe(true);
    expect(csv.slice(1).split("\r\n")).toEqual([
      "Nome;Telefone;Papel",
      "João (você);55 11 99999-9999;Criador",
      "Ana;;Participante",
      "Bia;55 11 90000-0002;Admin",
      "",
    ]);
  });

  it("protege contra fórmulas e escapa separadores", () => {
    const csv = membersCsv([{ name: '=HYPERLINK("x");a', phone: null, role: "member", me: false }], labels);
    expect(csv.split("\r\n")[1]).toBe(`"'=HYPERLINK(""x"");a";;Participante`);
  });
});
