import { useEffect, useRef, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import { avatarHue, initials } from "../../lib/format";
import { Icon } from "../../ui/Icon";

// Foto de perfil (E03): buscada só quando o avatar aparece na tela, guardada cifrada pelo núcleo por 24 h.
// Sem foto (ou ainda sem conexão): iniciais, ou ícone de grupo, sobre uma cor estável por conversa.
const known = new Map<string, { url: string | null; at: number }>();
const pending = new Map<string, Promise<string | null>>();
const RETRY_EMPTY_MS = 60_000;

function loadAvatar(jid: string): Promise<string | null> {
  const k = known.get(jid);
  if (k && (k.url || Date.now() - k.at < RETRY_EMPTY_MS)) return Promise.resolve(k.url);
  let p = pending.get(jid);
  if (!p) {
    p = commands
      .avatarUrl(jid)
      .then((u) => u ?? null)
      .catch(() => null)
      .then((u) => {
        known.set(jid, { url: u, at: Date.now() });
        pending.delete(jid);
        return u;
      });
    pending.set(jid, p);
  }
  return p;
}

export function Avatar({ id, name, size = 44, group = false }: { id: string; name: string; size?: number; group?: boolean }) {
  const hue = avatarHue(id);
  const [url, setUrl] = useState<string | null>(known.get(id)?.url ?? null);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!id.includes("@") || !ref.current) return;
    let alive = true;
    const io = new IntersectionObserver(
      ([e]) => {
        if (!e?.isIntersecting) return;
        io.disconnect();
        void loadAvatar(id).then((u) => alive && setUrl(u));
      },
      { rootMargin: "100px" },
    );
    io.observe(ref.current);
    return () => {
      alive = false;
      io.disconnect();
    };
  }, [id]);

  return (
    <div
      ref={ref}
      aria-hidden
      className="avatar relative flex shrink-0 items-center justify-center overflow-hidden rounded-full font-semibold"
      style={{ width: size, height: size, fontSize: Math.round(size * 0.36), ["--h" as string]: hue }}
    >
      {group ? <Icon name="contacts" size={Math.round(size * 0.5)} /> : initials(name)}
      {url && (
        <img
          src={url}
          alt=""
          className="absolute inset-0 h-full w-full object-cover"
          onError={() => {
            // Foto trocada ou apagada: volta às iniciais e busca de novo na próxima vez.
            known.delete(id);
            setUrl(null);
          }}
        />
      )}
    </div>
  );
}
