import { describe, expect, it } from "vitest";
import { toInt16 } from "./voiceCapture";

describe("captura de voz", () => {
  it("converte para 16 bits com saturação", () => {
    expect(toInt16(new Float32Array([0, 1, -1, 0.5, 2, -3]))).toEqual([0, 32767, -32768, 16384, 32767, -32768]);
  });
});
