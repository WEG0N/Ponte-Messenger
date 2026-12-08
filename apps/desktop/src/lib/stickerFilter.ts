// Figurinhas (0.1.14): coleções (o pacote gravado em cada figurinha) e busca por emoji ou nome da coleção. Sem IO.
import type { StickerView } from "./ipc/bindings";

/** "fav" = favoritas; "" = todas; outro texto = nome da coleção. */
export type StickerCollection = string;

/** Sem o seletor de variação (❤ e ❤️ são o mesmo emoji para a busca). */
const bare = (s: string) => s.replace(/️/g, "").trim();

/** Coleções presentes, da que tem mais figurinhas para a que tem menos (empate: ordem alfabética). */
export function stickerCollections(list: Pick<StickerView, "pack">[]): string[] {
  const count = new Map<string, number>();
  for (const s of list) if (s.pack) count.set(s.pack, (count.get(s.pack) ?? 0) + 1);
  return [...count.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([p]) => p);
}

/**
 * Filtra pela coleção e pela busca: um emoji acha as figurinhas marcadas com ele; texto acha pelo nome da coleção ou
 * pelos emojis que a palavra descreve (`viaWords`, da busca de emojis: "riso" → 😂…).
 */
export function filterStickers<T extends Pick<StickerView, "pack" | "emojis" | "favorite">>(
  list: T[],
  collection: StickerCollection,
  query: string,
  viaWords: string[] = [],
): T[] {
  const q = bare(query).toLocaleLowerCase();
  const words = new Set(viaWords.map(bare));
  return list.filter((s) => {
    if (collection === "fav" && !s.favorite) return false;
    if (collection !== "fav" && collection !== "" && s.pack !== collection) return false;
    if (!q) return true;
    if (s.emojis.some((e) => q.includes(bare(e)) || bare(e).includes(q) || words.has(bare(e)))) return true;
    return (s.pack ?? "").toLocaleLowerCase().includes(q);
  });
}
