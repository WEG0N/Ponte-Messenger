// Status (Fase 9): cores, fontes, duração de cada status e separação da lista. Sem IO (testado em statusLook.test.ts).
import type { StatusItem, StatusOverview, StatusPerson } from "./ipc/bindings";
import { t } from "./i18n";

/** Cores de fundo para status de texto (0xRRGGBB; o núcleo põe a opacidade). Tons próprios do Ponte. */
export const STATUS_COLORS = [0x2f7d4f, 0x4a7347, 0x0e8461, 0x2e5e8c, 0x5b4b8a, 0x9a4a6b, 0xb5651d, 0x3d4a52];

/** Fontes do status de texto (índice enviado ao WhatsApp). */
export const STATUS_FONTS: { label: string; css: string }[] = [
  { label: t("Padrão"), css: "inherit" },
  { label: t("Serifa"), css: "Georgia, 'Times New Roman', serif" },
  { label: t("Manuscrita"), css: "'Segoe Script', 'Segoe Print', cursive" },
  { label: t("Máquina"), css: "Consolas, 'Courier New', monospace" },
  { label: t("Destaque"), css: "Impact, 'Arial Black', sans-serif" },
];

/** 0xAARRGGBB (ou 0xRRGGBB) → cor CSS opaca. */
export function argbToCss(argb: number | null | undefined): string {
  const rgb = (argb ?? STATUS_COLORS[0]!) & 0xffffff;
  return `#${rgb.toString(16).padStart(6, "0")}`;
}

export function fontCss(font: number | null | undefined): string {
  return STATUS_FONTS[font ?? 0]?.css ?? "inherit";
}

/** Tempo na tela: texto e foto 6 s (texto longo um pouco mais); vídeo, a duração (até 30 s). */
export function itemDurationMs(it: StatusItem): number {
  const m = it.message;
  if (m.kind === "video") return Math.min(30, Math.max(3, m.media?.duration_secs ?? 15)) * 1000;
  if (m.kind === "voice_note" || m.kind === "audio") return Math.min(60, Math.max(1, m.media?.duration_secs ?? 15)) * 1000;
  const extra = Math.min(6000, Math.max(0, ((m.body?.length ?? 0) - 120) * 30));
  return 6000 + extra;
}

/** Separa a lista como o app oficial: recentes (há algo não visto), vistos e silenciados. */
export function splitPeople(o: StatusOverview): { recent: StatusPerson[]; viewed: StatusPerson[]; muted: StatusPerson[] } {
  const recent: StatusPerson[] = [];
  const viewed: StatusPerson[] = [];
  const muted: StatusPerson[] = [];
  for (const p of o.people) {
    if (p.muted) muted.push(p);
    else if (p.all_viewed) viewed.push(p);
    else recent.push(p);
  }
  return { recent, viewed, muted };
}

/** Primeiro status ainda não visto (onde o visualizador começa), ou o primeiro. */
export function startIndex(items: StatusItem[]): number {
  const i = items.findIndex((x) => !x.viewed);
  return i < 0 ? 0 : i;
}
