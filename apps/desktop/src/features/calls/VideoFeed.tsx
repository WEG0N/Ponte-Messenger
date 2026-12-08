// Vídeo da chamada (J03): o quadro mais recente (JPEG gerado no núcleo) é buscado de novo assim que o anterior
// carrega, a ~15 qps. Sem quadro ainda (câmera ligando, vídeo do outro lado não chegou), tenta de novo em instantes.
import { useEffect, useRef, useState } from "react";
import { t } from "../../lib/i18n";

const FRAME_MS = 66;

/** `which`: "local" (o que esta conta envia), "remote" (o primeiro vídeo recebido) ou "f/<n>" (um vídeo recebido). */
export function VideoFeed({ which, mirror = false, label, className = "" }: { which: string; mirror?: boolean; label?: string; className?: string }) {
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
          alt={label ?? (which === "local" ? t("Seu vídeo") : t("Vídeo recebido"))}
          className={`h-full w-full ${which === "local" ? "object-cover" : "object-contain"} ${mirror ? "-scale-x-100" : ""} ${has ? "" : "opacity-0"}`}
          onLoad={() => {
            setHas(true);
            next(FRAME_MS);
          }}
          onError={() => next(300)}
        />
      )}
      {!has && (
        <div className="absolute inset-0 flex items-center justify-center text-xs text-white/60">
          {which === "local" ? t("Ligando o vídeo…") : t("Aguardando o vídeo…")}
        </div>
      )}
    </div>
  );
}
