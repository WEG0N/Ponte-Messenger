// Bloqueio do app (K09): estado vindo do núcleo e trava por tempo sem uso. A conta do tempo não tem IO (testada em
// lock.test.ts).
import { useEffect, useState } from "react";
import { commands, events, type LockState } from "./ipc/bindings";
import { t } from "./i18n";

export const IDLE_OPTIONS = [
  { min: 0, label: t("Só ao fechar a janela") },
  { min: 1, label: t("Depois de 1 minuto sem uso") },
  { min: 5, label: t("Depois de 5 minutos sem uso") },
  { min: 15, label: t("Depois de 15 minutos sem uso") },
  { min: 60, label: t("Depois de 1 hora sem uso") },
] as const;

/** Já passou do tempo sem uso? */
export function idleExpired(lastActivityMs: number, now: number, idleMinutes: number): boolean {
  return idleMinutes > 0 && now - lastActivityMs >= idleMinutes * 60_000;
}

/** Estado do bloqueio; com tempo sem uso configurado, trava sozinho. */
export function useLock(): LockState | null {
  const [s, setS] = useState<LockState | null>(null);
  useEffect(() => {
    void commands
      .lockState()
      .then(setS)
      // Sem resposta do núcleo, a interface abre; a mídia continua travada no núcleo se houver bloqueio.
      .catch(() => setS({ mode: "off", locked: false, idle_minutes: 0, hello_available: false, wait_ms: 0 }));
    const un = events.lockStateEvent.listen((e) => setS(e.payload));
    return () => {
      void un.then((f) => f());
    };
  }, []);

  const watch = s != null && s.mode !== "off" && !s.locked && s.idle_minutes > 0;
  const minutes = s?.idle_minutes ?? 0;
  useEffect(() => {
    if (!watch) return;
    let last = Date.now();
    const touch = () => {
      last = Date.now();
    };
    const opts = { passive: true, capture: true } as const;
    for (const ev of ["pointerdown", "pointermove", "keydown", "wheel"]) window.addEventListener(ev, touch, opts);
    const t = window.setInterval(() => {
      if (idleExpired(last, Date.now(), minutes)) void commands.lockNow().catch(() => {});
    }, 15_000);
    return () => {
      window.clearInterval(t);
      for (const ev of ["pointerdown", "pointermove", "keydown", "wheel"]) window.removeEventListener(ev, touch, opts);
    };
  }, [watch, minutes]);
  return s;
}
