import { describe, expect, it } from "vitest";
import { codeGroups } from "./securityCode";

describe("código de segurança", () => {
  it("separa em 12 grupos de 5", () => {
    const g = codeGroups("300354477692869396892869876765458257569162576843440918079131");
    expect(g).toHaveLength(12);
    expect(g[0]).toBe("30035");
    expect(g[11]).toBe("79131");
  });
  it("recusa código incompleto", () => {
    expect(codeGroups("123")).toEqual([]);
  });
});
