// Qualidade das fotos enviadas (D01), como no app oficial: "Padrão" reduz para até 1600 px no lado maior (arquivo
// leve, rápido para quem recebe) e "HD" para até 4096 px. Antes o Ponte mandava sempre o arquivo original, às vezes
// com dezenas de MB. A redução é feita na interface (canvas, JPEG) e o resultado entra no lugar do arquivo preparado.
// A escolha fica guardada neste computador.
import { commands, type PreparedMedia } from "./ipc/bindings";

export type PhotoQuality = "standard" | "hd";

const KEY = "ponte.fotoQualidade";

export const LIMITS: Record<PhotoQuality, { side: number; bytes: number; jpeg: number }> = {
  standard: { side: 1600, bytes: 1_000_000, jpeg: 0.8 },
  hd: { side: 4096, bytes: 8_000_000, jpeg: 0.9 },
};

export function savedQuality(): PhotoQuality {
  try {
    return localStorage.getItem(KEY) === "hd" ? "hd" : "standard";
  } catch {
    return "standard";
  }
}

export function saveQuality(q: PhotoQuality) {
  try {
    localStorage.setItem(KEY, q);
  } catch {
    /* sem armazenamento: vale só agora */
  }
}

/** Tamanho final (lado maior no limite, proporção mantida). */
export function fitSize(w: number, h: number, side: number): { w: number; h: number } {
  const k = Math.min(1, side / Math.max(w, h));
  return { w: Math.max(1, Math.round(w * k)), h: Math.max(1, Math.round(h * k)) };
}

/** A foto precisa ser refeita: maior que o limite, pesada demais ou num formato que o celular pode não abrir. */
export function needsShrink(w: number, h: number, bytes: number, mime: string, q: PhotoQuality): boolean {
  const l = LIMITS[q];
  if (Math.max(w, h) > l.side || bytes > l.bytes) return true;
  return mime !== "image/jpeg" && mime !== "image/png";
}

/** Nome do arquivo com a extensão .jpg. */
export function jpgName(name: string): string {
  const base = name.replace(/\.[^./\\]+$/, "") || "foto";
  return `${base}.jpg`;
}

function loadImage(url: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("não foi possível abrir a foto"));
    img.src = url;
  });
}

/** Devolve a foto na qualidade pedida: a mesma, se já serve; senão uma nova preparada (e a antiga é descartada). */
export async function shrinkPhoto(p: PreparedMedia, q: PhotoQuality): Promise<PreparedMedia> {
  if (p.kind !== "image" || p.gif) return p;
  const img = await loadImage(p.url);
  const w = img.naturalWidth;
  const h = img.naturalHeight;
  if (!w || !h || !needsShrink(w, h, p.size ?? 0, p.mimetype, q)) return p;
  const l = LIMITS[q];
  const size = fitSize(w, h, l.side);
  const c = document.createElement("canvas");
  c.width = size.w;
  c.height = size.h;
  const ctx = c.getContext("2d");
  if (!ctx) return p;
  // JPEG não tem transparência: fundo branco, como o app oficial.
  ctx.fillStyle = "#ffffff";
  ctx.fillRect(0, 0, size.w, size.h);
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, 0, 0, size.w, size.h);
  const blob = await new Promise<Blob | null>((r) => c.toBlob(r, "image/jpeg", l.jpeg));
  if (!blob || (p.size != null && blob.size >= p.size)) return p;
  const bytes = Array.from(new Uint8Array(await blob.arrayBuffer()));
  const out = await commands.prepareMediaBytes(jpgName(p.name), bytes);
  void commands.discardPrepared(p.file).catch(() => {});
  return out;
}
