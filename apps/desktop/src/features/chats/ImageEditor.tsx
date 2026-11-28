// Editor antes de enviar (D13): girar, recortar (arrastar um retângulo), desenhar à mão e pôr texto, com desfazer.
// Tudo no canvas da interface; o resultado vira um arquivo preparado novo (JPEG) no lugar do original.
import { useEffect, useRef, useState } from "react";
import { commands, type PreparedMedia } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";
import { errorText, t } from "../../lib/i18n";

type Mode = "draw" | "crop" | "text";
type Rect = { x: number; y: number; w: number; h: number };
const COLORS = ["#ffffff", "#000000", "#e53935", "#fdd835", "#43a047", "#1e88e5"];
const MAX_HISTORY = 15;

function copy(src: HTMLCanvasElement): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = src.width;
  c.height = src.height;
  c.getContext("2d")?.drawImage(src, 0, 0);
  return c;
}

export function ImageEditor({ media, onClose, onDone }: { media: PreparedMedia; onClose: () => void; onDone: (p: PreparedMedia) => void }) {
  const view = useRef<HTMLCanvasElement>(null);
  const [img, setImg] = useState<HTMLCanvasElement | null>(null);
  const [history, setHistory] = useState<HTMLCanvasElement[]>([]);
  const [mode, setMode] = useState<Mode>("draw");
  const [color, setColor] = useState(COLORS[2]!);
  const [crop, setCrop] = useState<Rect | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const drag = useRef<{ x: number; y: number } | null>(null);
  // Texto: o clique marca o lugar; o campo na barra escreve.
  const [textAt, setTextAt] = useState<{ x: number; y: number } | null>(null);
  const [textValue, setTextValue] = useState("");

  // Carrega a imagem preparada (servida cifrada pelo núcleo).
  useEffect(() => {
    const i = new Image();
    i.crossOrigin = "anonymous";
    i.onload = () => {
      const c = document.createElement("canvas");
      c.width = i.naturalWidth;
      c.height = i.naturalHeight;
      c.getContext("2d")?.drawImage(i, 0, 0);
      setImg(c);
    };
    i.onerror = () => setError(t("Não foi possível abrir a imagem."));
    i.src = media.url;
  }, [media.url]);

  // Mostra a imagem atual (e o retângulo do recorte) no quadro da tela.
  useEffect(() => {
    const v = view.current;
    const ctx = v?.getContext("2d");
    if (!v || !ctx || !img) return;
    v.width = img.width;
    v.height = img.height;
    ctx.drawImage(img, 0, 0);
    if (crop) {
      ctx.fillStyle = "rgba(0,0,0,0.5)";
      ctx.fillRect(0, 0, img.width, img.height);
      ctx.drawImage(img, crop.x, crop.y, crop.w, crop.h, crop.x, crop.y, crop.w, crop.h);
      ctx.strokeStyle = "#fff";
      ctx.lineWidth = Math.max(2, img.width / 300);
      ctx.strokeRect(crop.x, crop.y, crop.w, crop.h);
    }
  }, [img, crop]);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, onClose]);

  const commit = (next: HTMLCanvasElement) => {
    if (img) setHistory((h) => [...h.slice(-(MAX_HISTORY - 1)), img]);
    setImg(next);
  };
  const point = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const k = (img?.width ?? 1) / r.width;
    return { x: (e.clientX - r.left) * k, y: (e.clientY - r.top) * k };
  };
  const lineWidth = () => Math.max(3, (img?.width ?? 1000) / 200);

  function rotate() {
    if (!img) return;
    const c = document.createElement("canvas");
    c.width = img.height;
    c.height = img.width;
    const ctx = c.getContext("2d");
    if (!ctx) return;
    ctx.translate(c.width, 0);
    ctx.rotate(Math.PI / 2);
    ctx.drawImage(img, 0, 0);
    setCrop(null);
    commit(c);
  }

  function applyCrop() {
    if (!img || !crop || crop.w < 8 || crop.h < 8) return;
    const c = document.createElement("canvas");
    c.width = Math.round(crop.w);
    c.height = Math.round(crop.h);
    c.getContext("2d")?.drawImage(img, crop.x, crop.y, crop.w, crop.h, 0, 0, c.width, c.height);
    setCrop(null);
    commit(c);
  }

  async function finish() {
    if (!img) return;
    setBusy(true);
    setError(null);
    try {
      const blob = await new Promise<Blob | null>((r) => img.toBlob(r, "image/jpeg", 0.92));
      if (!blob) throw new Error(t("Não foi possível salvar a imagem."));
      const bytes = Array.from(new Uint8Array(await blob.arrayBuffer()));
      const name = media.name.replace(/\.[^.]+$/, "") + " (editada).jpg";
      const p = await commands.prepareMediaBytes(name, bytes);
      void commands.discardPrepared(media.file).catch(() => {});
      onDone(p);
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }

  const tool = (m: Mode, icon: "edit" | "copy" | "smile", label: string) => (
    <button
      type="button"
      aria-pressed={mode === m}
      title={label}
      aria-label={label}
      className={`flex h-9 items-center gap-1.5 rounded-lg px-2.5 text-sm ${mode === m ? "bg-white text-[#101614]" : "hover:bg-white/10"}`}
      onClick={() => {
        setMode(m);
        if (m !== "crop") setCrop(null);
      }}
    >
      <Icon name={icon} size={16} /> {label}
    </button>
  );

  return (
    <div role="dialog" aria-label={t("Editar imagem")} className="fixed inset-0 z-[60] flex flex-col bg-[#101614] p-4 text-white">
      <div className="flex flex-wrap items-center gap-1.5">
        <button type="button" aria-label={t("Cancelar")} className="flex h-9 w-9 items-center justify-center rounded-full hover:bg-white/10" onClick={onClose} disabled={busy}>
          <Icon name="close" size={20} />
        </button>
        <span className="mr-2 font-medium">{t("Editar imagem")}</span>
        {tool("draw", "edit", t("Desenhar"))}
        {tool("text", "smile", t("Texto"))}
        {tool("crop", "copy", t("Recortar"))}
        <button type="button" className="flex h-9 items-center gap-1.5 rounded-lg px-2.5 text-sm hover:bg-white/10" onClick={rotate}>
          <Icon name="refresh" size={16} /> {t("Girar")}
        </button>
        <button
          type="button"
          disabled={history.length === 0}
          className="flex h-9 items-center rounded-lg px-2.5 text-sm hover:bg-white/10 disabled:opacity-40"
          onClick={() => {
            const prev = history.at(-1);
            if (!prev) return;
            setHistory((h) => h.slice(0, -1));
            setCrop(null);
            setImg(prev);
          }}
        >
          {t("Desfazer")}
        </button>
        {mode !== "crop" && (
          <div className="ml-2 flex gap-1" role="radiogroup" aria-label={t("Cor")}>
            {COLORS.map((c) => (
              <button key={c} type="button" role="radio" aria-checked={color === c} aria-label={c} className={`h-6 w-6 rounded-full border-2 ${color === c ? "border-white" : "border-white/30"}`} style={{ background: c }} onClick={() => setColor(c)} />
            ))}
          </div>
        )}
        {mode === "text" && textAt && (
          <form
            className="ml-2 flex items-center gap-1"
            onSubmit={(e) => {
              e.preventDefault();
              const text = textValue.trim();
              if (!img || !text) return;
              const c = copy(img);
              const ctx = c.getContext("2d");
              if (!ctx) return;
              const size = Math.max(24, img.width / 18);
              ctx.font = `bold ${size}px 'Segoe UI', sans-serif`;
              ctx.lineJoin = "round";
              ctx.lineWidth = size / 6;
              ctx.strokeStyle = color === "#000000" ? "#ffffff" : "#000000";
              ctx.fillStyle = color;
              ctx.strokeText(text, textAt.x, textAt.y);
              ctx.fillText(text, textAt.x, textAt.y);
              commit(c);
              setTextAt(null);
              setTextValue("");
            }}
          >
            <input autoFocus maxLength={80} aria-label={t("Texto")} placeholder={t("Escreva e tecle Enter")} className="rounded-lg bg-white/10 px-2 py-1.5 text-sm outline-none placeholder:text-white/50" value={textValue} onChange={(e) => setTextValue(e.target.value)} />
          </form>
        )}
        {mode === "crop" && crop && (
          <button type="button" className="ml-2 rounded-lg bg-white px-3 py-1.5 text-sm font-medium text-[#101614]" onClick={applyCrop}>
            {t("Aplicar recorte")}
          </button>
        )}
        <span className="flex-1" />
        <button type="button" disabled={busy || !img} className="rounded-lg bg-accent px-4 py-2 text-sm font-medium text-on-accent disabled:opacity-50" onClick={() => void finish()}>
          {busy ? t("Salvando…") : t("Pronto")}
        </button>
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center p-4">
        {img ? (
          <canvas
            ref={view}
            aria-label={mode === "crop" ? t("Arraste para marcar o recorte") : mode === "text" ? t("Clique onde vai o texto") : t("Arraste para desenhar")}
            className="max-h-full max-w-full cursor-crosshair touch-none"
            onPointerDown={(e) => {
              if (!img) return;
              const p = point(e);
              if (mode === "text") {
                setTextAt(p);
                return;
              }
              e.currentTarget.setPointerCapture(e.pointerId);
              drag.current = p;
              if (mode === "draw") commit(copy(img));
              else setCrop({ x: p.x, y: p.y, w: 0, h: 0 });
            }}
            onPointerMove={(e) => {
              const d = drag.current;
              if (!d || !img) return;
              const p = point(e);
              if (mode === "draw") {
                const ctx = img.getContext("2d");
                if (!ctx) return;
                ctx.strokeStyle = color;
                ctx.lineWidth = lineWidth();
                ctx.lineCap = "round";
                ctx.beginPath();
                ctx.moveTo(d.x, d.y);
                ctx.lineTo(p.x, p.y);
                ctx.stroke();
                drag.current = p;
                setImg(img); // mesma tela, desenhada por cima
                view.current?.getContext("2d")?.drawImage(img, 0, 0);
              } else if (mode === "crop") {
                const x = Math.max(0, Math.min(d.x, p.x));
                const y = Math.max(0, Math.min(d.y, p.y));
                setCrop({ x, y, w: Math.min(img.width - x, Math.abs(p.x - d.x)), h: Math.min(img.height - y, Math.abs(p.y - d.y)) });
              }
            }}
            onPointerUp={() => (drag.current = null)}
          />
        ) : (
          <span className="text-white/70">{error ?? t("Carregando…")}</span>
        )}
      </div>
      {error && img && <p className="m-0 text-center text-sm text-danger">{error}</p>}
    </div>
  );
}
