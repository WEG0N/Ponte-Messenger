import { describe, expect, it } from "vitest";
import { allComponents, copyleft, filterComponents, sourceUrl, webUrl } from "./licenses";

describe("licenças", () => {
  const all = allComponents();

  it("a lista gerada está completa", () => {
    expect(all.length).toBeGreaterThan(100);
    expect(all.every((c) => c.name && c.license && c.license !== "?")).toBe(true);
    for (const n of ["tauri", "whatsapp-rust", "react", "libsqlite3-sys"]) expect(all.some((c) => c.name === n)).toBe(true);
  });

  it("nenhuma dependência só com licença copyleft entrou sem revisão", () => {
    expect(copyleft(all)).toEqual([]);
    expect(copyleft([{ name: "x", version: "1", license: "AGPL-3.0-only", url: "" }])).toHaveLength(1);
    expect(copyleft([{ name: "x", version: "1", license: "MIT OR LGPL-2.1", url: "" }])).toHaveLength(0);
  });

  it("endereço do código-fonte só se for https", () => {
    expect(sourceUrl({ VITE_SOURCE_URL: "https://example.org/ponte/releases/v0.1.0" })).toBe("https://example.org/ponte/releases/v0.1.0");
    expect(sourceUrl({ VITE_SOURCE_URL: "javascript:alert(1)" })).toBeNull();
    expect(sourceUrl({})).toBeNull();
  });

  it("filtra e monta endereços", () => {
    expect(filterComponents(all, "whatsapp-rust").some((c) => c.name === "whatsapp-rust")).toBe(true);
    expect(filterComponents(all, "")).toHaveLength(all.length);
    expect(webUrl("git+https://github.com/a/b.git")).toBe("https://github.com/a/b");
    expect(webUrl("javascript:alert(1)")).toBeNull();
  });
});
