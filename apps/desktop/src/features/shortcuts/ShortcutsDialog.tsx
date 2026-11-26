// Lista dos atalhos de teclado (L08), aberta por Ctrl+/ ou pelas Configurações.
import { useEffect } from "react";
import { SHORTCUTS } from "../../lib/shortcuts";
import { t } from "../../lib/i18n";

export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [onClose]);
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6" onClick={onClose}>
      <div role="dialog" aria-modal="true" aria-label={t("Atalhos de teclado")} className="flex max-h-full w-full max-w-md flex-col gap-3 rounded-2xl bg-surface p-5 shadow-xl" onClick={(e) => e.stopPropagation()}>
        <h2 className="m-0 text-lg font-semibold">{t("Atalhos de teclado")}</h2>
        <dl className="m-0 flex flex-col divide-y divide-border overflow-y-auto text-sm">
          {SHORTCUTS.map((s) => (
            <div key={s.action} className="flex items-center justify-between gap-4 py-1.5">
              <dt>{s.label}</dt>
              <dd className="m-0">
                <kbd className="rounded border border-border bg-surface-2 px-1.5 py-0.5 font-mono text-xs">{s.keys}</kbd>
              </dd>
            </div>
          ))}
          <div className="flex items-center justify-between gap-4 py-1.5">
            <dt>{t("Enviar a mensagem")}</dt>
            <dd className="m-0">
              <kbd className="rounded border border-border bg-surface-2 px-1.5 py-0.5 font-mono text-xs">{t("Enter")}</kbd>
            </dd>
          </div>
          <div className="flex items-center justify-between gap-4 py-1.5">
            <dt>{t("Fechar menus e janelas")}</dt>
            <dd className="m-0">
              <kbd className="rounded border border-border bg-surface-2 px-1.5 py-0.5 font-mono text-xs">{t("Esc")}</kbd>
            </dd>
          </div>
        </dl>
        <button type="button" className="self-end rounded-lg px-3 py-1.5 text-sm hover:bg-surface-2" onClick={onClose}>
          {t("Fechar")}
        </button>
      </div>
    </div>
  );
}
