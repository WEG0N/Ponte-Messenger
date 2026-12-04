// Papel de parede com foto própria: a imagem escolhida é reduzida (até 1600 px, JPEG) e guardada neste computador, no
// armazenamento da janela; as conversas a usam quando o papel de parede é "custom". Sem a imagem, fica o padrão.
import { useEffect, useState } from "react";

const KEY = "ponte.papelDeParede";
const EVENT = "ponte:papel-de-parede";
const MAX = 1600;

export function wallpaperImage(): string | null {
  try {
    return localStorage.getItem(KEY);
  } catch {
    return null;
  }
}

/** Lê a imagem, reduz e guarda; devolve se deu certo (imagem grande demais para guardar não entra). */
export async function setWallpaperImage(file: Blob): Promise<boolean> {
  const bitmap = await createImageBitmap(file);
  const scale = Math.min(1, MAX / Math.max(bitmap.width, bitmap.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(bitmap.width * scale);
  canvas.height = Math.round(bitmap.height * scale);
  canvas.getContext("2d")?.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  bitmap.close();
  const url = canvas.toDataURL("image/jpeg", 0.82);
  try {
    localStorage.setItem(KEY, url);
  } catch {
    return false;
  }
  window.dispatchEvent(new Event(EVENT));
  return true;
}

/** A imagem atual, atualizada quando outra é escolhida. */
export function useWallpaperImage(): string | null {
  const [url, setUrl] = useState(wallpaperImage);
  useEffect(() => {
    const on = () => setUrl(wallpaperImage());
    window.addEventListener(EVENT, on);
    window.addEventListener("storage", on);
    return () => {
      window.removeEventListener(EVENT, on);
      window.removeEventListener("storage", on);
    };
  }, []);
  return url;
}
