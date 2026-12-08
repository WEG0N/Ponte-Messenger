// Peças puras da 0.1.12: divisória de não lidas, pedido de pulo, texto grande colado, Desfazer, prévia de
// documentos, dicas da primeira abertura e o motivo da faixa sem conexão.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { firstUnread, isLongPaste, onJumpRequest, pasteFileName, requestJump, takeJump } from "./unread";
import { dismiss, done, flushAll, hideKey, later, undo, UNDO_MS, useHidden } from "./undo";
import { docPreviewKind } from "./gallery";
import { allTips, pendingTips } from "../features/onboarding/Tips";
import { offlineReason } from "../ui/ConnectionBanner";

const msg = (id: string, from_me = false, kind = "text") => ({ id, from_me, kind });

describe("divisória de não lidas", () => {
  it("a n-ésima recebida de trás para frente, pulando as minhas e as de sistema", () => {
    const list = [msg("a"), msg("b"), msg("eu", true), msg("c"), msg("sis", false, "system"), msg("d")];
    expect(firstUnread(list, 1)).toBe("d");
    expect(firstUnread(list, 2)).toBe("c");
    expect(firstUnread(list, 3)).toBe("b");
    expect(firstUnread(list, 0)).toBeNull();
    // Mais não lidas do que o carregado: sem divisória.
    expect(firstUnread(list, 9)).toBeNull();
  });
});

describe("pular até a mensagem", () => {
  it("só a conversa certa pega o pedido, uma vez, e quem escuta é avisado", () => {
    const seen = vi.fn();
    const off = onJumpRequest(seen);
    requestJump({ chat: "a@s.whatsapp.net", id: "M1", ts: 5 });
    expect(seen).toHaveBeenCalledTimes(1);
    expect(takeJump("b@s.whatsapp.net")).toBeNull();
    expect(takeJump("a@s.whatsapp.net")).toEqual({ chat: "a@s.whatsapp.net", id: "M1", ts: 5 });
    expect(takeJump("a@s.whatsapp.net")).toBeNull();
    off();
    requestJump({ chat: "c", id: "x", ts: null });
    expect(seen).toHaveBeenCalledTimes(1);
    takeJump("c");
  });
});

describe("texto grande colado", () => {
  it("por tamanho ou por número de linhas", () => {
    expect(isLongPaste("oi")).toBe(false);
    expect(isLongPaste("x".repeat(3000))).toBe(true);
    // 58 quebras = 59 linhas; 59 quebras = 60 linhas.
    expect(isLongPaste("linha\n".repeat(58))).toBe(false);
    expect(isLongPaste("l\n".repeat(59))).toBe(true);
  });

  it("nome do arquivo: começo do texto, sem caracteres proibidos nem nomes reservados", () => {
    expect(pasteFileName("Relatório: vendas/março de 2026 e mais")).toBe("Relatório vendasmarço de 2026 e.txt");
    expect(pasteFileName("   ")).toBe("texto colado.txt");
    expect(pasteFileName("CON")).toBe("texto CON.txt");
    expect(pasteFileName("fim...")).toBe("fim.txt");
  });
});

describe("Desfazer", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    flushAll();
    vi.useRealTimers();
  });

  it("a ação adiada só acontece quando o aviso some, e o item fica escondido até lá", async () => {
    const commit = vi.fn(() => Promise.resolve());
    later("Mensagem apagada", commit, { hide: [hideKey("c", "m1")] });
    expect(commit).not.toHaveBeenCalled();
    vi.advanceTimersByTime(UNDO_MS - 1);
    expect(commit).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(commit).toHaveBeenCalledTimes(1);
  });

  it("Desfazer cancela a adiada e volta a mostrar", () => {
    const commit = vi.fn(() => Promise.resolve());
    const id = later("Saindo do grupo", commit, { hide: [hideKey("g", "x")] });
    undo(id);
    vi.advanceTimersByTime(UNDO_MS * 2);
    expect(commit).not.toHaveBeenCalled();
  });

  it("fechar o aviso faz a adiada na hora; a feita volta com o Desfazer", () => {
    const commit = vi.fn(() => Promise.resolve());
    dismiss(later("Mensagem apagada", commit));
    expect(commit).toHaveBeenCalledTimes(1);
    const revert = vi.fn(() => Promise.resolve());
    undo(done("Conversa arquivada", revert));
    expect(revert).toHaveBeenCalledTimes(1);
  });

  it("um quarto aviso confirma o mais antigo", () => {
    const first = vi.fn(() => Promise.resolve());
    later("1", first);
    later("2", () => Promise.resolve());
    later("3", () => Promise.resolve());
    expect(first).not.toHaveBeenCalled();
    later("4", () => Promise.resolve());
    expect(first).toHaveBeenCalledTimes(1);
  });

  it("chave de esconder separa conversa e mensagem", () => {
    expect(hideKey("a", "bc")).not.toBe(hideKey("ab", "c"));
    expect(typeof useHidden).toBe("function");
  });
});

describe("prévia de documentos", () => {
  it("PDF pela 1ª página, imagens como imagem, o resto sem prévia", () => {
    expect(docPreviewKind("Contrato.PDF")).toBe("pdf");
    expect(docPreviewKind("foto.jpeg")).toBe("image");
    expect(docPreviewKind("planilha.xlsx")).toBeNull();
    expect(docPreviewKind(null)).toBeNull();
  });
});

describe("dicas da primeira abertura", () => {
  it("as fechadas não voltam", () => {
    const all = allTips();
    expect(all.length).toBeGreaterThanOrEqual(3);
    expect(new Set(all.map((x) => x.id)).size).toBe(all.length);
    expect(pendingTips([all[0]!.id]).map((x) => x.id)).not.toContain(all[0]!.id);
    expect(pendingTips(all.map((x) => x.id))).toEqual([]);
  });
});

describe("faixa sem conexão", () => {
  it("o motivo provável", () => {
    expect(offlineReason("disconnected", false)).toMatch(/internet/);
    expect(offlineReason("connecting", true)).toMatch(/Conectando/);
    expect(offlineReason("disconnected", true)).toMatch(/tenta de novo/);
  });
});
