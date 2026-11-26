// Vídeo da chamada (J03): o quadro mais recente (JPEG gerado no núcleo) é buscado de novo assim que o anterior
// carrega, a ~15 qps. Sem quadro ainda (câmera ligando, vídeo do outro lado não chegou), tenta de novo em instantes.
import { useEffect, useRef, useState } from "react";

const FRAME_MS = 66;

export function VideoFeed({ which, mirror = false, className = "" }: { which: "remote" | "local"; mirror?: boolean; className?: string }) {
  const [src, setSrc] = useState<string | null>(null);
  const [has, setHas] = useState(false);
  const n = useRef(0);
  const timer = useRef<number | undefined>(undefined);
  const alive = useRef(true);

  const next = (delay: number) => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      if (!alive.current) return;
      n.current += 1;
      setSrc(`http://media.localhost/video/${which}?n=${n.current}`);
    }, delay);
  };

  useEffect(() => {
    alive.current = true;
    next(0);
    return () => {
      alive.current = false;
      window.clearTimeout(timer.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [which]);

  return (
    <div className={`relative overflow-hidden bg-black ${className}`}>
      {src && (
        <img
          src={src}
          alt={which === "remote" ? "Vídeo do contato" : "Sua câmera"}
          className={`h-full w-full object-cover ${mirror ? "-scale-x-100" : ""} ${has ? "" : "opacity-0"}`}
          onLoad={() => {
            setHas(true);
            next(FRAME_MS);
          }}
          onError={() => next(300)}
        />
      )}
      {!has && (
        <div className="absolute inset-0 flex items-center justify-center text-xs text-white/60">
          {which === "remote" ? "Aguardando o vídeo…" : "Ligando a câmera…"}
        </div>
      )}
    </div>
  );
}
