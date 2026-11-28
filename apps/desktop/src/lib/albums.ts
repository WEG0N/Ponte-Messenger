// Álbuns (D02): fotos e vídeos seguidos do mesmo álbum aparecem juntos, numa grade. Sem IO (testado em
// albums.test.ts).
import type { MessageView } from "./ipc/bindings";

/** Para cada posição da lista: o primeiro item de um álbum leva todos os itens; os seguintes ficam escondidos. */
export type AlbumSlot = { members: MessageView[] } | { hidden: true };

const albumable = (m: MessageView) =>
  m.album != null && !m.revoked && !m.view_once && (m.media?.kind === "image" || m.media?.kind === "video");

/** Agrupa itens seguidos do mesmo álbum e do mesmo autor (dois ou mais). */
export function albumRuns(msgs: MessageView[]): Map<number, AlbumSlot> {
  const out = new Map<number, AlbumSlot>();
  let i = 0;
  while (i < msgs.length) {
    const m = msgs[i]!;
    if (!albumable(m)) {
      i++;
      continue;
    }
    let j = i + 1;
    while (j < msgs.length) {
      const n = msgs[j]!;
      if (!albumable(n) || n.album !== m.album || n.from_me !== m.from_me || n.sender !== m.sender) break;
      j++;
    }
    if (j - i >= 2) {
      out.set(i, { members: msgs.slice(i, j) });
      for (let k = i + 1; k < j; k++) out.set(k, { hidden: true });
    }
    i = j;
  }
  return out;
}
