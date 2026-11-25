import { describe, expect, it } from "vitest";
import type { GroupView, MemberView } from "./ipc/bindings";
import {
  filterMembers,
  memberSummary,
  roleLabel,
  sendBlockedReason,
} from "./group";

const m = (
  name: string,
  role: MemberView["role"] = "member",
  me = false,
  phone: string | null = null,
): MemberView => ({
  jid: `${name}@s.whatsapp.net`,
  name,
  phone,
  role,
  me,
});

const g = (over: Partial<GroupView> = {}): GroupView => ({
  jid: "1@g.us",
  subject: "Teste",
  description: null,
  created_ms: null,
  creator_name: null,
  locked: false,
  announce: false,
  approval: false,
  all_can_add: false,
  my_role: "member",
  can_send: true,
  can_edit_info: true,
  can_add: false,
  i_am_admin: false,
  members: [m("Você", "member", true), m("Ana", "admin"), m("Bia")],
  ...over,
});

describe("grupos", () => {
  it("resume os participantes como o app oficial", () => {
    expect(memberSummary(g())).toBe("Ana, Bia, Você");
    expect(memberSummary(g(), 1)).toBe("Ana, mais 1, Você");
    expect(memberSummary(null)).toBe("Grupo");
    expect(memberSummary(g({ my_role: null }))).toMatch(/não participa/);
  });

  it("explica por que não dá para enviar", () => {
    expect(sendBlockedReason(g())).toBeNull();
    expect(sendBlockedReason(g({ can_send: false, announce: true }))).toMatch(
      /administradores/,
    );
    expect(sendBlockedReason(g({ can_send: false, my_role: null }))).toMatch(
      /não é mais participante/,
    );
  });

  it("rotula papéis", () => {
    expect(roleLabel(m("x", "super_admin"))).toBe("Criador do grupo");
    expect(roleLabel(m("x", "admin"))).toBe("Admin do grupo");
    expect(roleLabel(m("x"))).toBeNull();
  });

  it("filtra por nome sem acento e por número", () => {
    const ms = [m("João"), m("Ana", "member", false, "+55 11 90000-0001")];
    expect(filterMembers(ms, "joao").map((x) => x.name)).toEqual(["João"]);
    expect(filterMembers(ms, "0001").map((x) => x.name)).toEqual(["Ana"]);
    expect(filterMembers(ms, "  ")).toHaveLength(2);
  });
});
