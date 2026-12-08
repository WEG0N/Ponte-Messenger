// Avisos com "Desfazer" no rodapé (rodada 0.1.12): somem sozinhos depois de alguns segundos.
import { useEffect } from "react";
import { t } from "../lib/i18n";
import { dismiss, flushAll, undo, useUndoEntries } from "../lib/undo";
import { Icon } from "./Icon";

export function UndoToasts() {
  const list = useUndoEntries();
  // Fechando a janela: o que esperava o Desfazer acontece já.
  useEffect(() => {
    window.addEventListener("beforeunload", flushAll);
    return () => window.removeEventListener("beforeunload", flushAll);
  }, []);
  if (list.length === 0) return null;
  return (
    <div className="pointer-events-none fixed bottom-5 left-1/2 z-[60] flex -translate-x-1/2 flex-col items-center gap-2" role="status" aria-live="polite">
      {list.map((e) => (
        <div key={e.id} className="pointer-events-auto flex items-center gap-3 rounded-xl bg-[#222] py-2 pl-4 pr-2 text-sm text-white shadow-xl">
          <span>{e.text}</span>
          <button type="button" className="rounded-lg px-2 py-1 font-semibold text-[#7fd6a8] hover:bg-white/10" onClick={() => undo(e.id)}>
            {t("Desfazer")}
          </button>
          <button type="button" aria-label={t("Fechar")} className="flex h-7 w-7 items-center justify-center rounded-full text-white/70 hover:bg-white/10" onClick={() => dismiss(e.id)}>
            <Icon name="close" size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}
