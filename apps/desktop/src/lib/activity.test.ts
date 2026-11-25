import { describe, expect, it } from "vitest";
import { activityLabel, activityOf, applyActivity, pruneActivity } from "./activity";

describe("atividade (digitando)", () => {
  it("aparece, troca e some com idle", () => {
    applyActivity("a@s.whatsapp.net", "typing", null, 0);
    expect(activityLabel(activityOf("a@s.whatsapp.net")!)).toBe("digitando…");
    applyActivity("a@s.whatsapp.net", "recording", null, 0);
    expect(activityLabel(activityOf("a@s.whatsapp.net")!)).toBe("gravando áudio…");
    applyActivity("a@s.whatsapp.net", "idle", null, 0);
    expect(activityOf("a@s.whatsapp.net")).toBeNull();
  });

  it("expira sozinha se o aviso de parar se perder", () => {
    applyActivity("b@s.whatsapp.net", "typing", null, 1_000);
    pruneActivity(20_000);
    expect(activityOf("b@s.whatsapp.net")).not.toBeNull();
    pruneActivity(26_001);
    expect(activityOf("b@s.whatsapp.net")).toBeNull();
  });
});
