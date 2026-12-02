import { describe, expect, it } from "vitest";
import type { MemberView } from "./ipc/bindings";
import {
  insertMention,
  matchesAll,
  matchCandidates,
  mentionQuery,
  splitMentions,
} from "./mentions";

const ana: MemberView = {
  jid: "5511900000001@s.whatsapp.net",
  name: "Ana Júlia",
  phone: "+5511900000001",
  role: "member",
  me: false,
};
const bia: MemberView = {
  jid: "5511900000002@s.whatsapp.net",
  name: "Bia",
  phone: "+5511900000002",
  role: "admin",
  me: false,
};

describe("menções", () => {
  it("troca @número pelo nome só quando a pessoa foi citada", () => {
    const ms = [{ token: "5511900000001", name: "Ana", me: false }];
    expect(
      splitMentions("oi @5511900000001, tudo bem? @5511900000009", ms),
    ).toEqual([
      "oi ",
      { token: "5511900000001", name: "Ana", me: false },
      ", tudo bem? @5511900000009",
    ]);
    expect(splitMentions("email@5511900000001", ms)).toEqual([
      "email@5511900000001",
    ]);
    expect(splitMentions("sem menção", [])).toEqual(["sem menção"]);
  });

  it("detecta o @ sendo digitado", () => {
    expect(mentionQuery("oi @an", 6)).toEqual({ start: 3, query: "an" });
    expect(mentionQuery("@", 1)).toEqual({ start: 0, query: "" });
    expect(mentionQuery("email@x", 7)).toBeNull();
    expect(mentionQuery("oi", 2)).toBeNull();
  });

  it("filtra candidatos sem acento e insere o número", () => {
    expect(matchCandidates([ana, bia], "julia").map((m) => m.name)).toEqual([
      "Ana Júlia",
    ]);
    expect(matchCandidates([ana, bia], "")).toHaveLength(2);
    expect(insertMention("oi @an", 3, 6, ana)).toEqual({
      text: "oi @5511900000001 ",
      caret: 18,
    });
  });
  it("menção a todos: @all vira a parte de todos, e o termo mostra Todos", () => {
    const all = { token: "all", name: "todos", me: true };
    expect(splitMentions("@all reunião", [all])).toEqual([{ token: "all", name: "todos", me: true }, " reunião"]);
    expect(splitMentions("@allan chegou", [all])).toEqual(["@allan chegou"]);
    expect(matchesAll("")).toBe(true);
    expect(matchesAll("tod")).toBe(true);
    expect(matchesAll("ever")).toBe(true);
    expect(matchesAll("ana")).toBe(false);
  });
});
