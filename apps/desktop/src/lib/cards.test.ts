import { describe, expect, it } from "vitest";
import { MAX_CONTACTS, mapUrl, togglePick } from "./cards";

describe("cartões", () => {
  it("monta o mapa igual ao núcleo", () => {
    expect(mapUrl(-23_550_500, -46_633_300)).toBe(
      "https://www.openstreetmap.org/?mlat=-23.550500&mlon=-46.633300#map=16/-23.550500/-46.633300",
    );
  });

  it("marca, desmarca e respeita o máximo", () => {
    expect(togglePick([], "a")).toEqual(["a"]);
    expect(togglePick(["a", "b"], "a")).toEqual(["b"]);
    const full = Array.from({ length: MAX_CONTACTS }, (_, i) => String(i));
    expect(togglePick(full, "x")).toHaveLength(MAX_CONTACTS);
  });
});
