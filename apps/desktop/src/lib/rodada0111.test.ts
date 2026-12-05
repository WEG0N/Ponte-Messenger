// Peças puras da 0.1.11: ir para uma data, relógio da gravação com pausa, velocidade do player, qualidade das fotos,
// horário do Não perturbe e o recorte da figurinha.
import { describe, expect, it } from "vitest";
import { dayStart } from "../features/chats/ChatSearch";
import { recordedMs, togglePauseClock, type RecordingClock } from "./voiceCapture";
import { nextSpeed, trackKey } from "./voicePlayer";
import { fitSize, jpgName, needsShrink } from "./photoQuality";
import { minutesToTime, timeToMinutes } from "../features/settings/PreferenceSettings";
import { alphaFromMask, rgbFromRgba } from "../features/chats/StickerMaker";

describe("ir para uma data", () => {
  it("começo do dia local", () => {
    expect(dayStart("2026-03-15")).toBe(new Date(2026, 2, 15).getTime());
    expect(dayStart("15/03/2026")).toBeNull();
    expect(dayStart("")).toBeNull();
  });
});

describe("gravação com pausa", () => {
  it("não conta o tempo pausado", () => {
    let r: RecordingClock = { since: 1000, pausedAt: null, pausedTotal: 0 };
    expect(recordedMs(r, 4000)).toBe(3000);
    r = togglePauseClock(r, 4000);
    expect(recordedMs(r, 9000)).toBe(3000);
    r = togglePauseClock(r, 10_000);
    expect(r.pausedTotal).toBe(6000);
    expect(recordedMs(r, 12_000)).toBe(5000);
  });
});

describe("player de voz", () => {
  it("velocidades em ciclo e chave da faixa", () => {
    expect([nextSpeed(1), nextSpeed(1.5), nextSpeed(2), nextSpeed(3)]).toEqual([1.5, 2, 1, 1]);
    expect(trackKey("a", "b")).not.toBe(trackKey("a\nb", ""));
  });
});

describe("qualidade das fotos", () => {
  it("reduz pelo lado maior e mantém a proporção", () => {
    expect(fitSize(4000, 3000, 1600)).toEqual({ w: 1600, h: 1200 });
    expect(fitSize(800, 600, 1600)).toEqual({ w: 800, h: 600 });
    expect(fitSize(3000, 9000, 4096)).toEqual({ w: 1365, h: 4096 });
  });
  it("só refaz quando precisa", () => {
    expect(needsShrink(1200, 900, 300_000, "image/jpeg", "standard")).toBe(false);
    expect(needsShrink(2000, 900, 300_000, "image/jpeg", "standard")).toBe(true);
    expect(needsShrink(2000, 900, 300_000, "image/jpeg", "hd")).toBe(false);
    expect(needsShrink(1200, 900, 3_000_000, "image/jpeg", "standard")).toBe(true);
    expect(needsShrink(1200, 900, 300_000, "image/webp", "hd")).toBe(true);
    expect(jpgName("praia.HEIC")).toBe("praia.jpg");
    expect(jpgName(".png")).toBe("foto.jpg");
  });
});

describe("Não perturbe com horário", () => {
  it("minutos ↔ hora", () => {
    expect(minutesToTime(22 * 60)).toBe("22:00");
    expect(minutesToTime(7 * 60 + 5)).toBe("07:05");
    expect(timeToMinutes("07:05")).toBe(425);
    expect(timeToMinutes("24:00")).toBeNull();
    expect(timeToMinutes("")).toBeNull();
  });
});

describe("figurinha com fundo recortado", () => {
  it("RGB para o modelo e máscara como opacidade", () => {
    expect(rgbFromRgba([1, 2, 3, 255, 4, 5, 6, 0])).toEqual([1, 2, 3, 4, 5, 6]);
    expect(Array.from(alphaFromMask([0, 200]))).toEqual([0, 0, 0, 0, 0, 0, 0, 200]);
  });
});
