// Capturas automáticas para a revisão visual (rodada 0.1.11). Só com o motor simulado e PONTE_SNAPSHOT_DIR (o lado
// Rust confere): a interface abre as telas principais e o WebView2 fotografa cada uma. Nada disso roda com a conta real.
import { commands } from "./ipc/bindings";
import { t } from "./i18n";

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function waitFor(sel: string, ms: number): Promise<HTMLElement> {
  const end = Date.now() + ms;
  for (;;) {
    const el = document.querySelector<HTMLElement>(sel);
    if (el) return el;
    if (Date.now() > end) throw new Error(`não apareceu: ${sel}`);
    await wait(200);
  }
}

const byLabel = (label: string) => `[aria-label="${label.replace(/"/g, '\\"')}"]`;

async function shot(name: string) {
  // Dois quadros para a pintura assentar (fontes, imagens, animações curtas).
  await wait(900);
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  await commands.snapshot(name);
}

/** Percorre as telas e fotografa; ao fim o app fecha sozinho. */
export async function runSnapshots() {
  if (!(await commands.snapshotMode().catch(() => false))) return;
  let error: string | null = null;
  try {
    (await waitFor("[data-chat-row]", 20_000)).blur();
    await wait(1500);
    await shot("01-lista");
    (await waitFor("[data-chat-row]", 2_000)).click();
    await waitFor(byLabel(t("Emojis e figurinhas")), 5_000);
    await shot("02-conversa");
    (await waitFor(byLabel(t("Emojis e figurinhas")), 2_000)).click();
    await shot("03-emojis");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await wait(300);
    (await waitFor(byLabel(t("Configurações")), 2_000)).click();
    await shot("04-configuracoes");
    (await waitFor('[data-settings-row="chats"]', 2_000)).click();
    await shot("05-configuracoes-conversas");
  } catch (e) {
    error = e instanceof Error ? e.message : String(e);
  }
  await commands.snapshotDone(error);
}
