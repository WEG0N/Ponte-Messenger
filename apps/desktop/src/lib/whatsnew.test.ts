import { beforeEach, describe, expect, it } from "vitest";
import { compareVersions, notesBetween, takeWhatsNew, type Release } from "./whatsnew";

const list: Release[] = [
  { version: "0.3.0", notes: "c" },
  { version: "0.2.0", notes: "b" },
  { version: "0.1.0", notes: "a" },
];

describe("o que há de novo", () => {
  beforeEach(() => localStorage.removeItem("ponte.lastVersion"));

  it("compara versões", () => {
    expect(compareVersions("0.10.0", "0.9.9")).toBe(1);
    expect(compareVersions("1.0.0", "1.0.0")).toBe(0);
    expect(compareVersions("0.1.0", "0.2.0")).toBe(-1);
  });

  it("mostra as versões puladas, da mais nova para a mais antiga", () => {
    expect(notesBetween(list, "0.1.0", "0.3.0").map((r) => r.version)).toEqual(["0.3.0", "0.2.0"]);
    expect(notesBetween(list, "0.3.0", "0.3.0")).toEqual([]);
    expect(notesBetween(list, null, "0.3.0")).toEqual([]);
    expect(notesBetween(list, "0.3.0", "0.2.0")).toEqual([]);
  });

  it("instalação nova só registra; a próxima versão mostra as notas uma vez", () => {
    expect(takeWhatsNew("0.1.0", list)).toEqual([]);
    expect(takeWhatsNew("0.1.0", list)).toEqual([]);
    expect(takeWhatsNew("0.2.0", list).map((r) => r.version)).toEqual(["0.2.0"]);
    expect(takeWhatsNew("0.2.0", list)).toEqual([]);
  });
});
