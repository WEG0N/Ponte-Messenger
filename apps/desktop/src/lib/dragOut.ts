// Arrastar mídia da conversa para o Explorador (M05): o arrasto do Windows começa quando o mouse anda alguns pixels
// com o botão esquerdo apertado. Um clique parado continua abrindo a mídia.
import { useRef } from "react";
import type React from "react";

/** Distância (px) que o mouse anda, de botão apertado, antes de virar arrasto. */
export const DRAG_THRESHOLD = 8;

export function passedThreshold(origin: { x: number; y: number }, x: number, y: number): boolean {
  return Math.hypot(x - origin.x, y - origin.y) >= DRAG_THRESHOLD;
}

/** Handlers para o bloco da mídia; `start` chama o arrasto nativo. Sem `enabled`, só impede o arrasto do navegador. */
export function useDragOut(enabled: boolean, start: () => void) {
  const origin = useRef<{ x: number; y: number } | null>(null);
  return {
    onMouseDown: (e: React.MouseEvent) => {
      origin.current = enabled && e.button === 0 ? { x: e.clientX, y: e.clientY } : null;
    },
    onMouseMove: (e: React.MouseEvent) => {
      const o = origin.current;
      if (!o) return;
      if ((e.buttons & 1) === 0) {
        origin.current = null;
        return;
      }
      if (!passedThreshold(o, e.clientX, e.clientY)) return;
      origin.current = null;
      start();
    },
    onMouseUp: () => {
      origin.current = null;
    },
    // O arrasto do navegador levaria só o endereço interno da mídia.
    onDragStart: (e: React.DragEvent) => e.preventDefault(),
  };
}
