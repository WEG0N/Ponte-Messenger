// Rodada 0.1.14: marcar várias conversas, mensagens de voz em sequência, conversa em PDF.
import { describe, expect, it } from "vitest";
import type { MessageView } from "./ipc/bindings";
import { pickActions, pickChats } from "./chatPick";
import { asPdfHtml } from "./exportChat";
import { filterStickers, stickerCollections } from "./stickerFilter";
import { emojisIn } from "../features/chats/StickerMaker";
import { clampClip, clipChanged } from "../features/chats/VideoTrim";
import { bannerTitle } from "../ui/ConnectionBanner";
import { nextVoiceAfter } from "./voicePlayer";

describe("marcar várias conversas", () => {
  const order = ["a", "b", "c", "d", "e"];
  it("Ctrl+clique alterna uma", () => {
    const one = pickChats(order, new Set(), null, "b", false);
    expect([...one]).toEqual(["b"]);
    expect([...pickChats(order, one, "b", "b", false)]).toEqual([]);
  });
  it("Shift+clique marca do último clique até ali, nos dois sentidos", () => {
    expect([...pickChats(order, new Set(["b"]), "b", "d", true)].sort()).toEqual(["b", "c", "d"]);
    expect([...pickChats(order, new Set(["d"]), "d", "a", true)].sort()).toEqual(["a", "b", "c", "d"]);
  });
  it("Shift sem âncora (ou fora da lista) só alterna", () => {
    expect([...pickChats(order, new Set(), null, "c", true)]).toEqual(["c"]);
    expect([...pickChats(order, new Set(), "z", "c", true)]).toEqual(["c"]);
  });
  it("oferece ler se alguma tem não lidas; desarquivar se todas estão arquivadas", () => {
    expect(pickActions([{ unread: 0, marked_unread: false, archived: false }, { unread: 2, marked_unread: false, archived: true }])).toEqual({ read: true, archived: false });
    expect(pickActions([{ unread: 0, marked_unread: false, archived: true }])).toEqual({ read: false, archived: true });
  });
});

describe("mensagens de voz em sequência", () => {
  const voice = (id: string, from_me = false) => ({ id, from_me, media: { kind: "voice_note" } });
  it("toca a seguinte se ela é de voz recebida", () => {
    const list = [voice("1"), voice("2"), { id: "3", from_me: false, media: null }, voice("4", true)];
    expect(nextVoiceAfter(list, "1")?.id).toBe("2");
    expect(nextVoiceAfter(list, "2")).toBeNull();
    expect(nextVoiceAfter(list, "x")).toBeNull();
    expect(nextVoiceAfter([voice("a"), voice("b", true)], "a")).toBeNull();
  });
});

describe("conversa em PDF", () => {
  const msg = (over: Partial<MessageView>): MessageView =>
    ({
      id: "M1",
      from_me: false,
      sender_name: "Ana",
      ts_ms: new Date(2026, 11, 4, 9, 5).getTime(),
      kind: "text",
      body: "oi",
      placeholder: null,
      media: null,
      revoked: false,
      view_once: false,
      ...over,
    }) as MessageView;
  const jpeg = "data:image/jpeg;base64,AAAA";

  it("separa os dias e escapa o texto", () => {
    const html = asPdfHtml(
      [msg({ body: '<img src=x onerror="alert(1)">' }), msg({ id: "M2", ts_ms: new Date(2026, 11, 5, 8, 0).getTime() })],
      "<b>",
      true,
    new Map(),
    );
    expect(html).not.toContain("<img src=x");
    expect(html).not.toContain("<script");
    expect(html.match(/class="day"/g)?.length).toBe(2);
    expect(html).toContain("&lt;b&gt;");
  });

  it("põe a foto no lugar da etiqueta e recusa o que não é imagem embutida", () => {
    const foto = msg({ kind: "image", body: "praia", media: { kind: "image" } as MessageView["media"] });
    const html = asPdfHtml([foto], "Ana", false, new Map([["M1", jpeg]]));
    expect(html).toContain(`src="${jpeg}"`);
    expect(html).not.toContain("&lt;Foto&gt;");
    const ruim = asPdfHtml([foto], "Ana", false, new Map([["M1", 'x" onerror="alert(1)']]));
    expect(ruim).not.toContain("onerror");
    expect(ruim).toContain("&lt;Foto&gt;");
  });
});

describe("coleções e busca de figurinhas", () => {
  const st = (pack: string | null, emojis: string[], favorite = false) => ({ pack, emojis, favorite });
  const list = [st("Gatos", ["😂", "❤️"]), st("Gatos", ["😿"]), st("Memes", ["😂"], true), st(null, [])];
  it("lista as coleções, da maior para a menor", () => {
    expect(stickerCollections(list)).toEqual(["Gatos", "Memes"]);
  });
  it("filtra por coleção, favoritas e emoji", () => {
    expect(filterStickers(list, "Gatos", "")).toHaveLength(2);
    expect(filterStickers(list, "fav", "")).toHaveLength(1);
    expect(filterStickers(list, "", "😂")).toHaveLength(2);
    expect(filterStickers(list, "", "❤")).toHaveLength(1);
    expect(filterStickers(list, "", "mem")).toHaveLength(1);
    expect(filterStickers(list, "", "triste", ["😿", "😢"])).toHaveLength(1);
  });
});

describe("emojis da figurinha criada", () => {
  it("pega só os emojis, até 3", () => {
    expect(emojisIn("oi 😂 tudo ❤️ bem 👍🏽 🎉")).toEqual(["😂", "❤️", "👍🏽"]);
    expect(emojisIn("sem emoji")).toEqual([]);
    expect(emojisIn("👨‍👩‍👧")).toEqual(["👨‍👩‍👧"]);
  });
});

describe("cortar vídeo", () => {
  it("mantém o trecho dentro do vídeo e com pelo menos 1 s", () => {
    expect(clampClip(-3, 50, 30)).toEqual([0, 30]);
    expect(clampClip(10, 10.2, 30)).toEqual([10, 11]);
    expect(clampClip(29.8, 30, 30)).toEqual([29, 30]);
    expect(clampClip(0, 5, 0.5)).toEqual([0, 0.5]);
  });
  it("só regrava quando muda algo", () => {
    expect(clipChanged(0, 30, 30, false)).toBe(false);
    expect(clipChanged(0, 30, 30, true)).toBe(true);
    expect(clipChanged(2, 30, 30, false)).toBe(true);
    expect(clipChanged(0, 25, 30, false)).toBe(true);
  });
});

describe("faixa de conexão", () => {
  it("conectando não é 'sem conexão'", () => {
    expect(bannerTitle("connecting", true, 45)).toBe("Conectando há 45 s");
    expect(bannerTitle("connecting", true, 5)).toBe("Conectando");
    expect(bannerTitle("connecting", false, 45)).toBe("Sem conexão há 45 s");
    expect(bannerTitle("disconnected", true, 12)).toBe("Sem conexão há 12 s");
  });
});
