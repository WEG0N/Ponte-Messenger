import { describe, expect, it } from "vitest";
import { onInfoRequest, requestInfo, takeInfoRequest } from "./infoRequest";

describe("pedido de abrir os dados", () => {
  it("a conversa que abre depois consome o pedido uma vez", () => {
    requestInfo("a@s.whatsapp.net");
    expect(takeInfoRequest("b@s.whatsapp.net")).toBe(false);
    expect(takeInfoRequest("a@s.whatsapp.net")).toBe(true);
    expect(takeInfoRequest("a@s.whatsapp.net")).toBe(false);
  });
  it("a conversa já aberta é avisada", () => {
    let opened = 0;
    const stop = onInfoRequest("a@s.whatsapp.net", () => opened++);
    requestInfo("b@s.whatsapp.net");
    requestInfo("a@s.whatsapp.net");
    stop();
    requestInfo("a@s.whatsapp.net");
    expect(opened).toBe(1);
    takeInfoRequest("a@s.whatsapp.net");
    takeInfoRequest("b@s.whatsapp.net");
  });
});
