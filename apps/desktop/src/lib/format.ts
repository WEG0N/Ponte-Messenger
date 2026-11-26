// Formatação da lista de conversas (pt-BR). Funções puras, testadas em format.test.ts.
import { currentLang, t } from "./i18n";

const DAY = 86_400_000;

/** Tempo em ms vindo do núcleo. O gerador de tipos declara `f64` como `number | null` (o JSON não tem NaN). */
export type Ms = number | null;

/** Hora para hoje, "Ontem", dia da semana nesta semana, data completa antes disso. */
export function formatChatTime(ms: Ms, now: number = Date.now()): string {
  if (!ms) return "";
  const d = new Date(ms);
  const today = new Date(now);
  const startOfToday = new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime();
  if (ms >= startOfToday) {
    return d.toLocaleTimeString(currentLang(), { hour: "2-digit", minute: "2-digit" });
  }
  if (ms >= startOfToday - DAY) return t("Ontem");
  if (ms >= startOfToday - 6 * DAY) {
    const w = d.toLocaleDateString(currentLang(), { weekday: "long" });
    return w.charAt(0).toUpperCase() + w.slice(1);
  }
  return d.toLocaleDateString(currentLang(), { day: "2-digit", month: "2-digit", year: "numeric" });
}

/** Hora de uma mensagem dentro da conversa. */
export function formatMessageTime(ms: Ms): string {
  if (ms == null) return "";
  return new Date(ms).toLocaleTimeString(currentLang(), { hour: "2-digit", minute: "2-digit" });
}

/** Separador de dia na conversa: "Hoje", "Ontem" ou a data. */
export function formatDayLabel(ms: Ms, now: number = Date.now()): string {
  if (ms == null) return "";
  const d = new Date(ms);
  const today = new Date(now);
  const startOfToday = new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime();
  if (ms >= startOfToday) return t("Hoje");
  if (ms >= startOfToday - DAY) return t("Ontem");
  return d.toLocaleDateString(currentLang(), { day: "2-digit", month: "long", year: "numeric" });
}

export function sameDay(a: Ms, b: Ms): boolean {
  if (a == null || b == null) return false;
  const x = new Date(a);
  const y = new Date(b);
  return x.getFullYear() === y.getFullYear() && x.getMonth() === y.getMonth() && x.getDate() === y.getDate();
}

/** Iniciais para o avatar: "Ana Souza" → "AS", "+5511…" → "#". */
export function initials(name: string): string {
  const clean = name.trim();
  if (!clean || /^[+\d\s()-]+$/.test(clean)) return "#";
  const parts = clean.split(/\s+/).filter((p) => /\p{L}/u.test(p));
  if (parts.length === 0) return clean.charAt(0).toUpperCase();
  const first = parts[0]!.charAt(0);
  const last = parts.length > 1 ? parts[parts.length - 1]!.charAt(0) : "";
  return (first + last).toUpperCase();
}

/** Matiz estável (0–359) a partir do identificador, para a cor do avatar. */
export function avatarHue(id: string): number {
  let h = 0;
  for (let i = 0; i < id.length; i++) h = (h * 31 + id.charCodeAt(i)) >>> 0;
  return h % 360;
}

/** Silêncio ativo agora? 0 = som ativo; -1 = para sempre; > 0 = até (ms). */
export function isMuted(mutedUntilMs: Ms, now: number = Date.now()): boolean {
  if (mutedUntilMs == null) return false;
  return mutedUntilMs === -1 || mutedUntilMs > now;
}

export const MUTE_OPTIONS: { label: string; ms: number | null }[] = [
  { label: t("8 horas"), ms: 8 * 3_600_000 },
  { label: t("1 semana"), ms: 7 * DAY },
  { label: t("Sempre"), ms: null },
];

/** Tamanho de arquivo legível: "820 B", "1,4 MB", "2,1 GB". */
export function formatSize(bytes: number | null): string {
  const b = bytes ?? 0;
  if (b < 1024) return t("{0} B", { 0: b });
  const units = ["KB", "MB", "GB"];
  let v = b / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toLocaleString(currentLang(), { maximumFractionDigits: v < 10 ? 1 : 0 })} ${units[i]}`;
}

/** Duração de áudio e vídeo: "0:07", "1:15", "1:02:05". */
export function formatClock(secs: number): string {
  const s = Math.max(0, Math.round(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}
