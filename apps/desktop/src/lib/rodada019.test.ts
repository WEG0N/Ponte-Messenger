// Peças puras da 0.1.9: agendamento (horários), janela separada (endereço) e exportação (texto e página).
import { describe, expect, it } from "vitest";
import type { MessageView } from "./ipc/bindings";
import { asHtml, asText, messageText, stamp } from "./exportChat";
import { localInput, quickTimes } from "../features/chats/ScheduleDialog";
import { popoutChat } from "../features/chats/ChatWindow";

const msg = (over: Partial<MessageView>): MessageView =>
  ({
    id: "M1",
    from_me: false,
    sender_name: "Ana",
    sender: "1@s.whatsapp.net",
    ts_ms: new Date(2026, 11, 4, 9, 5).getTime(),
    kind: "text",
    body: "oi",
    placeholder: null,
    status: null,
    failed: false,
    quoted: null,
    reactions: [],
    edited: false,
    revoked: false,
    starred: false,
    forwarded: false,
    forwarded_many: false,
    view_once: false,
    gif: false,
    round: false,
    sticker_audio: false,
    album: null,
    sender_label: null,
    card: null,
    media: null,
    mentions: [],
    transcript: null,
    ...over,
  }) as MessageView;

describe("agendar mensagem", () => {
  it("o campo de data usa a hora local, sem segundos", () => {
    expect(localInput(new Date(2026, 0, 2, 3, 4, 59).getTime())).toBe("2026-01-02T03:04");
  });

  it("atalhos: daqui a 1 hora (minuto cheio) e amanhã às 9h e às 18h", () => {
    const now = new Date(2026, 11, 4, 14, 30, 20).getTime();
    const [hour, nine, six] = quickTimes(now);
    expect(hour!.ms).toBeGreaterThanOrEqual(now + 3_600_000);
    expect(hour!.ms % 60_000).toBe(0);
    expect(new Date(nine!.ms)).toEqual(new Date(2026, 11, 5, 9, 0, 0, 0));
    expect(new Date(six!.ms)).toEqual(new Date(2026, 11, 5, 18, 0, 0, 0));
  });
});

describe("janela separada", () => {
  it("aceita só um endereço de conversa válido", () => {
    expect(popoutChat("#chat=5511900000001%40s.whatsapp.net")).toBe("5511900000001@s.whatsapp.net");
    expect(popoutChat("#chat=120363000000000001@g.us")).toBe("120363000000000001@g.us");
    expect(popoutChat("#chat=<script>")).toBeNull();
    expect(popoutChat("#outra=1")).toBeNull();
    expect(popoutChat("")).toBeNull();
  });
});

describe("exportar conversa", () => {
  it("texto no formato do celular, com mídia como <Foto> e nome do participante no grupo", () => {
    const list = [
      msg({ body: "bom dia" }),
      msg({ id: "M2", from_me: true, body: null, kind: "image", media: { file_name: null } as MessageView["media"] }),
    ];
    const txt = asText(list, "Grupo", true);
    expect(txt).toContain(`${stamp(list[0]!.ts_ms!)} - Ana: bom dia`);
    expect(txt).toContain("- Você: <Foto>");
    expect(messageText(msg({ kind: "document", body: null, media: { file_name: "a.pdf" } as MessageView["media"] }))).toBe("<Documento> a.pdf");
  });

  it("a página escapa o conteúdo", () => {
    const html = asHtml([msg({ body: '<img src=x onerror="alert(1)">' })], "<b>", false);
    expect(html).not.toContain("<img src=x");
    expect(html).toContain("&lt;img src=x onerror=&quot;alert(1)&quot;&gt;");
    expect(html).toContain("<title>&lt;b&gt;</title>");
  });
});
