import { describe, expect, it } from "vitest";
import { avatarHue, formatChatTime, formatClock, formatDayLabel, formatSize, initials, isMuted, sameDay } from "./format";

const NOW = new Date(2026, 10, 24, 15, 30).getTime(); // 24/11/2026 15:30 (terça)

describe("formatChatTime", () => {
  it("hora hoje, Ontem, dia da semana e data", () => {
    expect(formatChatTime(new Date(2026, 10, 24, 9, 5).getTime(), NOW)).toBe("09:05");
    expect(formatChatTime(new Date(2026, 10, 23, 22, 0).getTime(), NOW)).toBe("Ontem");
    expect(formatChatTime(new Date(2026, 10, 20, 10, 0).getTime(), NOW)).toMatch(/^Sexta/);
    expect(formatChatTime(new Date(2026, 9, 1, 10, 0).getTime(), NOW)).toBe("01/10/2026");
    expect(formatChatTime(0, NOW)).toBe("");
  });
});

describe("formatDayLabel / sameDay", () => {
  it("rótulos de dia", () => {
    expect(formatDayLabel(new Date(2026, 10, 24, 1).getTime(), NOW)).toBe("Hoje");
    expect(formatDayLabel(new Date(2026, 10, 23, 1).getTime(), NOW)).toBe("Ontem");
    expect(sameDay(new Date(2026, 10, 24, 1).getTime(), new Date(2026, 10, 24, 23).getTime())).toBe(true);
  });
});

describe("initials / avatarHue / isMuted", () => {
  it("iniciais e cor estável", () => {
    expect(initials("Ana Souza")).toBe("AS");
    expect(initials("bruno")).toBe("B");
    expect(initials("+5511999990000")).toBe("#");
    expect(avatarHue("x@s.whatsapp.net")).toBe(avatarHue("x@s.whatsapp.net"));
  });
  it("silêncio", () => {
    expect(isMuted(0, NOW)).toBe(false);
    expect(isMuted(-1, NOW)).toBe(true);
    expect(isMuted(NOW + 1000, NOW)).toBe(true);
    expect(isMuted(NOW - 1000, NOW)).toBe(false);
  });
});

describe("tamanho de arquivo", () => {
  it("em B, KB, MB e GB", () => {
    expect(formatSize(820)).toBe("820 B");
    expect(formatSize(1536)).toBe("1,5 KB");
    expect(formatSize(1_468_006)).toBe("1,4 MB");
    expect(formatSize(2 * 1024 ** 3)).toBe("2 GB");
  });
  it("duração de áudio e vídeo", () => {
    expect(formatClock(7)).toBe("0:07");
    expect(formatClock(75)).toBe("1:15");
    expect(formatClock(3725)).toBe("1:02:05");
  });
});
