// A fonte de emoji própria (Noto Color Emoji, em emoji-font.css) tem os desenhos em COLRv1. Em parte dos Windows 10 o
// navegador embutido carrega a fonte mas não desenha nada com ela: os emojis ficavam invisíveis (e o seletor, vazio).
// Por isso ela só entra no texto (classe `noto-emoji` no <html>, em app.css) depois de um teste: desenhar um emoji num
// canvas só com ela e ver se saiu algum pixel. Se não sair, fica a fonte de emoji do Windows.

let works = false;
let check: Promise<boolean> | undefined;

/** A fonte própria desenha neste computador (só vale depois de `checkEmojiFont`). */
export function emojiFontWorks(): boolean {
  return works;
}

/** Testa a fonte uma vez por abertura; as chamadas seguintes recebem o mesmo resultado. */
export function checkEmojiFont(): Promise<boolean> {
  check ??= test().then((ok) => {
    works = ok;
    document.documentElement.classList.toggle("noto-emoji", ok);
    return ok;
  });
  return check;
}

async function test(): Promise<boolean> {
  // O jsdom dos testes não tem canvas nem fontes.
  if (/jsdom/i.test(globalThis.navigator?.userAgent ?? "")) return false;
  try {
    // Sem a fonte carregada, o canvas desenharia com a do Windows e o teste daria certo à toa.
    const faces = await document.fonts.load("32px 'Noto Color Emoji'", "😀");
    if (faces.length === 0) return false;
    const c = document.createElement("canvas");
    c.width = c.height = 40;
    const pen = c.getContext("2d", { willReadFrequently: true });
    if (!pen) return false;
    pen.font = "32px 'Noto Color Emoji'";
    pen.textBaseline = "top";
    pen.fillText("😀", 0, 0);
    const px = pen.getImageData(0, 0, 40, 40).data;
    for (let i = 3; i < px.length; i += 4) if (px[i]! > 0) return true;
    return false;
  } catch {
    return false;
  }
}
