// Formatação de texto do WhatsApp (C02): *negrito*, _itálico_, ~tachado~, `código`, ```monoespaçado```,
// citação "> ", listas "- " / "* " e "1. ". Função pura: a interface renderiza os blocos sem HTML cru.
//
// Regras do app oficial: o marcador de abertura vem no início, depois de espaço ou de pontuação; o de fechamento
// vem antes do fim, de espaço ou de pontuação; o conteúdo não começa nem termina com espaço. Assim, "2*3*4" e
// "nome_do_arquivo" continuam texto puro.

export type Inline =
  | { t: "text"; v: string }
  | { t: "b" | "i" | "s"; c: Inline[] }
  | { t: "code"; v: string };

export type Block =
  | { t: "p"; c: Inline[] }
  | { t: "quote"; c: Inline[] }
  | { t: "ul"; items: Inline[][] }
  | { t: "ol"; start: number; items: Inline[][] }
  | { t: "pre"; v: string };

const MARKS: Record<string, "b" | "i" | "s" | "code"> = { "*": "b", _: "i", "~": "s", "`": "code" };

const isWordChar = (ch: string | undefined) => ch !== undefined && /[\p{L}\p{N}]/u.test(ch);
const isSpace = (ch: string | undefined) => ch !== undefined && /\s/u.test(ch);

function pushText(out: Inline[], v: string) {
  if (!v) return;
  const last = out[out.length - 1];
  if (last && last.t === "text") last.v += v;
  else out.push({ t: "text", v });
}

/** Formatação dentro de uma linha (ou parágrafo). */
export function parseInline(src: string): Inline[] {
  const out: Inline[] = [];
  let i = 0;
  let plain = "";
  while (i < src.length) {
    const ch = src[i]!;
    const kind = MARKS[ch];
    const opens =
      kind !== undefined &&
      !isWordChar(src[i - 1]) &&
      src[i + 1] !== undefined &&
      !isSpace(src[i + 1]) &&
      src[i + 1] !== ch;
    if (opens) {
      // Procura o fechamento na mesma linha.
      let j = i + 2;
      let close = -1;
      while (j < src.length && src[j] !== "\n") {
        if (src[j] === ch && !isSpace(src[j - 1]) && !isWordChar(src[j + 1])) {
          close = j;
          break;
        }
        j++;
      }
      if (close > i + 1) {
        pushText(out, plain);
        plain = "";
        const inner = src.slice(i + 1, close);
        if (kind === "code") out.push({ t: "code", v: inner });
        else out.push({ t: kind!, c: parseInline(inner) });
        i = close + 1;
        continue;
      }
    }
    plain += ch;
    i++;
  }
  pushText(out, plain);
  return out;
}

const BULLET = /^[-*] (.*)$/;
const NUMBERED = /^(\d{1,3})\. (.*)$/;
const QUOTE = /^> ?(.*)$/;

/** Mensagem inteira → blocos. */
export function parseMessage(src: string): Block[] {
  const blocks: Block[] = [];
  // Blocos monoespaçados primeiro: o conteúdo deles não é formatado.
  const parts = src.split(/```([\s\S]+?)```/);
  parts.forEach((part, k) => {
    if (k % 2 === 1) {
      blocks.push({ t: "pre", v: part });
      return;
    }
    let para: string[] = [];
    const flush = () => {
      if (para.length) {
        blocks.push({ t: "p", c: parseInline(para.join("\n")) });
        para = [];
      }
    };
    for (const line of part.split("\n")) {
      const b = BULLET.exec(line);
      const n = NUMBERED.exec(line);
      const q = QUOTE.exec(line);
      const last = blocks[blocks.length - 1];
      if (b) {
        flush();
        if (last?.t === "ul") last.items.push(parseInline(b[1]!));
        else blocks.push({ t: "ul", items: [parseInline(b[1]!)] });
      } else if (n) {
        flush();
        if (last?.t === "ol") last.items.push(parseInline(n[2]!));
        else blocks.push({ t: "ol", start: Number(n[1]), items: [parseInline(n[2]!)] });
      } else if (q) {
        flush();
        blocks.push({ t: "quote", c: parseInline(q[1]!) });
      } else {
        para.push(line);
      }
    }
    flush();
  });
  // Partes vazias entre blocos (por exemplo, a quebra de linha antes de ```) não viram parágrafos.
  return blocks.filter((b) => !(b.t === "p" && b.c.every((x) => x.t === "text" && !x.v.trim())));
}

/** Texto sem marcadores, para prévias e notificações. */
export function plainText(src: string): string {
  const flat = (c: Inline[]): string => c.map((x) => (x.t === "text" || x.t === "code" ? x.v : flat(x.c))).join("");
  return parseMessage(src)
    .map((b) => {
      switch (b.t) {
        case "pre":
          return b.v;
        case "p":
        case "quote":
          return flat(b.c);
        case "ul":
        case "ol":
          return b.items.map(flat).join("\n");
      }
    })
    .join("\n");
}
