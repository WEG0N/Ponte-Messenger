// Exportar conversa: todas as mensagens guardadas neste computador, num texto como o "Exportar conversa" do celular
// ("dd/mm/aaaa hh:mm - Nome: mensagem") ou numa página HTML com os balões. Mídia aparece como "<Foto>", "<Documento:
// nome>"… (os arquivos não vão junto). O texto é montado aqui (datas e nomes no idioma da interface) e o núcleo só
// grava o arquivo em Downloads.
import { commands, type MessageView } from "./ipc/bindings";
import { t } from "./i18n";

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

/** Exporta e devolve o caminho do arquivo salvo em Downloads. */
export async function exportChat(jid: string, title: string, group: boolean, format: "txt" | "html"): Promise<string> {
  const list = await allMessages(jid);
  const text = format === "txt" ? asText(list, title, group) : asHtml(list, title, group);
  const name = `${t("Conversa com {0}", { 0: title })}.${format}`;
  return commands.saveTextDownload(name, text);
}
