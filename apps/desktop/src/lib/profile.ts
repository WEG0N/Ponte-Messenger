// Perfil (L01): recorte quadrado da foto e textos. A parte de geometria não tem IO (testada em profile.test.ts).
import { t } from "./i18n";

/** Lado da foto enviada (o app oficial usa 640). */
export const PHOTO_SIZE = 640;

/** O quadrado central de uma imagem `w × h`, com o zoom (1 = o maior quadrado que cabe). */
export function centerSquare(w: number, h: number, zoom = 1): { sx: number; sy: number; size: number } {
  const side = Math.min(w, h) / Math.max(1, zoom);
  return { sx: (w - side) / 2, sy: (h - side) / 2, size: side };
}

/** Recorta o quadrado central e devolve um JPEG de `PHOTO_SIZE`, reduzindo a qualidade até caber em 1 MB. */
export async function squareJpeg(file: Blob, zoom = 1): Promise<Uint8Array> {
  const bmp = await createImageBitmap(file);
  try {
    const { sx, sy, size } = centerSquare(bmp.width, bmp.height, zoom);
    const canvas = document.createElement("canvas");
    canvas.width = PHOTO_SIZE;
    canvas.height = PHOTO_SIZE;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error(t("não foi possível preparar a foto"));
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(bmp, sx, sy, size, size, 0, 0, PHOTO_SIZE, PHOTO_SIZE);
    for (const q of [0.9, 0.8, 0.7, 0.5]) {
      const blob = await new Promise<Blob | null>((ok) => canvas.toBlob(ok, "image/jpeg", q));
      if (blob && blob.size <= 1024 * 1024) return new Uint8Array(await blob.arrayBuffer());
    }
    throw new Error(t("a foto ficou grande demais"));
  } finally {
    bmp.close();
  }
}

/** Quantos caracteres ainda cabem (contando emojis como o núcleo: por caractere). */
export function remaining(text: string, max: number): number {
  return max - Array.from(text).length;
}
