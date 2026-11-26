import { describe, expect, it } from "vitest";
import { KIND_LABEL } from "./storage";

describe("armazenamento", () => {
  it("nomeia os tipos que o núcleo aceita liberar", () => {
    for (const k of ["image", "video", "audio", "voice_note", "document", "sticker", "avatar"]) expect(KIND_LABEL[k]).toBeTruthy();
  });
});
