// Exportar conversa: todas as mensagens guardadas neste computador, num texto como o "Exportar conversa" do celular
// ("dd/mm/aaaa hh:mm - Nome: mensagem") ou numa página HTML com os balões. Mídia aparece como "<Foto>", "<Documento:
// nome>"… (os arquivos não vão junto). Ou em PDF (0.1.14), com separador de dia e as fotos e figurinhas já baixadas.
// O texto é montado aqui (datas e nomes no idioma da interface) e o núcleo só grava o arquivo em Downloads.
import { commands, type MessageView } from "./ipc/bindings";
import { currentLang, t } from "./i18n";

const PAGE = 500;

/** Todas as mensagens da conversa, da mais antiga para a mais nova. */
export async function allMessages(jid: string): Promise<MessageView[]> {
  const out: MessageView[] = [];
  let before: number | null = null;
  for (let i = 0; i < 400; i++) {
    const page = (await commands.chatMessages(jid, before, PAGE)) as MessageView[];
    if (page.length === 0) break;
    out.unshift(...page);
    const oldest = page[0]?.ts_ms ?? null;
    if (page.length < PAGE || oldest == null || oldest === before) break;
    before = oldest;
  }
  // Mensagens com o mesmo horário na borda da página podem vir duas vezes.
  const seen = new Set<string>();
  return out.filter((m) => {
    const k = `${m.id}|${m.from_me}`;
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

const two = (n: number) => String(n).padStart(2, "0");
export function stamp(ms: number): string {
  const d = new Date(ms);
  return `${two(d.getDate())}/${two(d.getMonth() + 1)}/${d.getFullYear()} ${two(d.getHours())}:${two(d.getMinutes())}`;
}

/** O conteúdo de uma mensagem em uma linha de texto. */
export function messageText(m: MessageView): string {
  const media =
    m.kind === "image" ? t("<Foto>") :
    m.kind === "video" ? t("<Vídeo>") :
    m.kind === "audio" ? t("<Áudio>") :
    m.kind === "voice_note" ? t("<Mensagem de voz>") :
    m.kind === "sticker" ? t("<Figurinha>") :
    m.kind === "document" ? `${t("<Documento>")}${m.media?.file_name ? ` ${m.media.file_name}` : ""}` :
    null;
  const body = m.body ?? m.placeholder ?? "";
  return [media, body].filter(Boolean).join(" ");
}

function who(m: MessageView, title: string, group: boolean): string {
  if (m.kind === "system") return "";
  if (m.from_me) return t("Você");
  return group ? (m.sender_name ?? t("Participante")) : title;
}

export function asText(list: MessageView[], title: string, group: boolean): string {
  const lines = list.map((m) => {
    const name = who(m, title, group);
    return `${stamp(m.ts_ms ?? 0)} - ${name ? `${name}: ` : ""}${messageText(m)}`;
  });
  return `${t("Conversa com {0}, exportada pelo Ponte Messenger em {1}.", { 0: title, 1: stamp(Date.now()) })}\r\n\r\n${lines.join("\r\n")}\r\n`;
}

const esc = (s: string) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);

export function asHtml(list: MessageView[], title: string, group: boolean): string {
  const rows = list
    .map((m) => {
      if (m.kind === "system") return `<p class="sys">${esc(messageText(m))}</p>`;
      const name = group && !m.from_me ? `<b>${esc(who(m, title, group))}</b>` : "";
      return `<div class="m ${m.from_me ? "out" : "in"}">${name}<span>${esc(messageText(m)).replace(/\n/g, "<br>")}</span><time>${stamp(m.ts_ms ?? 0)}</time></div>`;
    })
    .join("\n");
  return `<!doctype html><html lang="pt-BR"><meta charset="utf-8"><title>${esc(title)}</title>
<style>
body{margin:0;background:#eef1ea;font:15px/1.45 "Segoe UI",system-ui,sans-serif;color:#24291f}
main{max-width:760px;margin:0 auto;padding:24px 16px;display:flex;flex-direction:column;gap:6px}
h1{font-size:20px;margin:0 0 12px}.m{max-width:75%;padding:6px 10px;border-radius:12px;background:#fff;box-shadow:0 1px 1px #0001;display:flex;flex-direction:column}
.out{align-self:flex-end;background:#dae8d1}.m b{font-size:13px;color:#3e623b}.m time{align-self:flex-end;font-size:11px;color:#687360}
.sys{align-self:center;font-size:12px;color:#687360;margin:6px 0}
@media (prefers-color-scheme:dark){body{background:#111410;color:#e4e8df}.m{background:#1f241c}.out{background:#2f4229}.m b{color:#a3c99a}}
</style>
<main><h1>${esc(t("Conversa com {0}", { 0: title }))}</h1>
${rows}
</main></html>
`;
}

/** Dia por extenso, para o separador do PDF ("segunda-feira, 8 de dezembro de 2026"). */
export function dayHeading(ms: number): string {
  return new Date(ms).toLocaleDateString(currentLang(), { weekday: "long", day: "numeric", month: "long", year: "numeric" });
}

const hhmm = (ms: number) => new Date(ms).toLocaleTimeString(currentLang(), { hour: "2-digit", minute: "2-digit" });

/**
 * Página para o PDF (0.1.14): balões com nome, hora, separador de dia e as fotos e figurinhas (`pics`: id → imagem já
 * como `data:`). Sem scripts: tudo o que vem das mensagens passa por `esc`.
 */
export function asPdfHtml(list: MessageView[], title: string, group: boolean, pics: Map<string, string>): string {
  let day = "";
  const rows: string[] = [];
  for (const m of list) {
    const ts = m.ts_ms ?? 0;
    const d = dayHeading(ts);
    if (d !== day) {
      day = d;
      rows.push(`<p class="day">${esc(d)}</p>`);
    }
    if (m.kind === "system") {
      rows.push(`<p class="sys">${esc(messageText(m))}</p>`);
      continue;
    }
    const name = group && !m.from_me ? `<b>${esc(who(m, title, group))}</b>` : "";
    const pic = pics.get(m.id);
    const img = pic && /^data:image\/(jpeg|png|webp);base64,[A-Za-z0-9+/=]+$/.test(pic) ? `<img class="${m.kind === "sticker" ? "st" : "ph"}" src="${pic}" alt="">` : "";
    // Com a foto na página, a etiqueta "<Foto>" sobra; fica só a legenda.
    const text = img && (m.kind === "image" || m.kind === "sticker") ? (m.body ?? "") : messageText(m);
    const body = text ? `<span>${esc(text).replace(/\n/g, "<br>")}</span>` : "";
    rows.push(`<div class="m ${m.from_me ? "out" : "in"}${m.kind === "sticker" && img ? " bare" : ""}">${name}${img}${body}<time>${hhmm(ts)}</time></div>`);
  }
  return `<!doctype html><html lang="${currentLang()}"><meta charset="utf-8"><title>${esc(title)}</title>
<style>
@page{size:A4;margin:14mm 12mm}
*{-webkit-print-color-adjust:exact;print-color-adjust:exact}
body{margin:0;background:#fff;font:12.5px/1.45 "Segoe UI","Segoe UI Emoji",system-ui,sans-serif;color:#1f241c}
header{border-bottom:1px solid #d5dccf;padding-bottom:8px;margin-bottom:10px}
h1{font-size:18px;margin:0}header p{margin:2px 0 0;color:#687360;font-size:11px}
main{display:flex;flex-direction:column;gap:5px}
.m{max-width:72%;padding:5px 9px;border-radius:10px;background:#f1f3ee;display:flex;flex-direction:column;break-inside:avoid}
.out{align-self:flex-end;background:#dcebd3}.m b{font-size:11.5px;color:#3e623b}
.m time{align-self:flex-end;font-size:9.5px;color:#687360}
.m img.ph{max-width:100%;max-height:300px;border-radius:6px;margin:2px 0;object-fit:contain;align-self:flex-start}
.m img.st{width:120px;height:120px;object-fit:contain}
.bare{background:none;padding:0}
.day{align-self:center;margin:10px 0 4px;padding:2px 10px;border-radius:8px;background:#e7ebe3;font-size:10.5px;color:#4d5745;break-after:avoid}
.sys{align-self:center;font-size:10.5px;color:#687360;margin:4px 0}
</style>
<header><h1>${esc(t("Conversa com {0}", { 0: title }))}</h1><p>${esc(t("Exportada pelo Ponte Messenger em {0} · {1} mensagens", { 0: stamp(Date.now()), 1: String(list.length) }))}</p></header>
<main>
${rows.join("\n")}
</main></html>
`;
}

/** Foto reduzida (até 900 px no lado maior) em JPEG, para o PDF não ficar enorme. */
async function shrink(url: string, max = 900): Promise<string | null> {
  try {
    const blob = await (await fetch(url)).blob();
    const bmp = await createImageBitmap(blob);
    const k = Math.min(1, max / Math.max(bmp.width, bmp.height));
    const c = document.createElement("canvas");
    c.width = Math.max(1, Math.round(bmp.width * k));
    c.height = Math.max(1, Math.round(bmp.height * k));
    const g = c.getContext("2d");
    if (!g) return null;
    g.fillStyle = "#fff";
    g.fillRect(0, 0, c.width, c.height);
    g.drawImage(bmp, 0, 0, c.width, c.height);
    bmp.close();
    return c.toDataURL("image/jpeg", 0.82);
  } catch {
    return null;
  }
}

/** Figurinha como PNG (mantém o fundo transparente), pequena. */
async function stickerPng(url: string): Promise<string | null> {
  try {
    const bmp = await createImageBitmap(await (await fetch(url)).blob());
    const c = document.createElement("canvas");
    c.width = c.height = 240;
    const g = c.getContext("2d");
    if (!g) return null;
    const k = Math.min(240 / bmp.width, 240 / bmp.height);
    g.drawImage(bmp, (240 - bmp.width * k) / 2, (240 - bmp.height * k) / 2, bmp.width * k, bmp.height * k);
    bmp.close();
    return c.toDataURL("image/png");
  } catch {
    return null;
  }
}

/** Imagens para o PDF: as fotos e figurinhas já baixadas; das outras (e dos vídeos), a miniatura. */
async function pdfPictures(jid: string, list: MessageView[], onProgress?: (done: number, total: number) => void): Promise<Map<string, string>> {
  const pics = new Map<string, string>();
  const wanted = list.filter((m) => !m.revoked && !m.view_once && m.media && (m.kind === "image" || m.kind === "sticker" || m.kind === "video"));
  let done = 0;
  for (const m of wanted) {
    let pic: string | null = null;
    if (m.media?.downloaded && m.kind !== "video") {
      const url = await commands.mediaUrl(jid, m.id).catch(() => null);
      if (url) pic = m.kind === "sticker" ? await stickerPng(url) : await shrink(url);
    }
    pic ??= m.media?.thumbnail ?? null;
    if (pic) pics.set(m.id, pic);
    onProgress?.(++done, wanted.length);
  }
  return pics;
}

/** Exporta e devolve o caminho do arquivo salvo em Downloads. */
export async function exportChat(jid: string, title: string, group: boolean, format: "txt" | "html" | "pdf"): Promise<string> {
  const list = await allMessages(jid);
  if (format === "pdf") {
    const pics = await pdfPictures(jid, list);
    return commands.savePdfDownload(`${t("Conversa com {0}", { 0: title })}.pdf`, asPdfHtml(list, title, group, pics));
  }
  const text = format === "txt" ? asText(list, title, group) : asHtml(list, title, group);
  const name = `${t("Conversa com {0}", { 0: title })}.${format}`;
  return commands.saveTextDownload(name, text);
}
