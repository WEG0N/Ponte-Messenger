// Barra de título própria (no lugar da moldura do Windows), na cor do tema. Arrastar move a janela, clique duplo
// maximiza, e os botões chamam as ações reais da janela.
import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { BrandMark } from "./Brand";
import { t } from "../lib/i18n";

const win = () => getCurrentWindow();

function CaptionButton({ label, onClick, danger, children }: { label: string; onClick: () => void; danger?: boolean; children: React.ReactNode }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={`flex h-full w-[46px] items-center justify-center text-current opacity-80 transition-colors hover:opacity-100 ${
        danger ? "hover:bg-[#c42b1c] hover:text-white" : "hover:bg-rail-active-bg"
      }`}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

/** `workspace`: o trecho da esquerda continua a barra de ícones (como as colunas do app). */
export function TitleBar({ workspace }: { workspace: boolean }) {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const w = win();
    void w.isMaximized().then(setMaximized).catch(() => {});
    const un = w.onResized(() => void w.isMaximized().then(setMaximized).catch(() => {}));
    return () => {
      void un.then((f) => f());
    };
  }, []);

  const svg = { width: 10, height: 10, viewBox: "0 0 10 10", fill: "none", stroke: "currentColor", strokeWidth: 1 } as const;

  return (
    // Na área de trabalho a barra tem a cor da barra de ícones (formam um "L"); a marca fica alinhada com os ícones.
    <header
      className={`flex h-[38px] shrink-0 select-none items-stretch ${workspace ? "bg-rail text-rail-fg" : "bg-bg text-muted"}`}
      data-tauri-drag-region
    >
      <div className="flex flex-1 items-center gap-2.5 pl-[22px]" data-tauri-drag-region>
        <span className="pointer-events-none flex">
          <BrandMark size={22} />
        </span>
        <span className={`pointer-events-none text-[13px] ${workspace ? "font-medium text-rail-active" : ""}`}>{t("Ponte Messenger")}</span>
      </div>
      <div className="flex items-stretch">
        <CaptionButton label={t("Minimizar")} onClick={() => void win().minimize()}>
          <svg {...svg} aria-hidden>
            <path d="M0 5.5h10" />
          </svg>
        </CaptionButton>
        <CaptionButton label={maximized ? t("Restaurar") : t("Maximizar")} onClick={() => void win().toggleMaximize()}>
          {maximized ? (
            <svg {...svg} aria-hidden>
              <rect x="0.5" y="2.5" width="7" height="7" />
              <path d="M2.5 2.5V0.5h7v7h-2" />
            </svg>
          ) : (
            <svg {...svg} aria-hidden>
              <rect x="0.5" y="0.5" width="9" height="9" />
            </svg>
          )}
        </CaptionButton>
        <CaptionButton label={t("Fechar (continua na bandeja)")} danger onClick={() => void win().close()}>
          <svg {...svg} aria-hidden>
            <path d="M0.5 0.5l9 9M9.5 0.5l-9 9" />
          </svg>
        </CaptionButton>
      </div>
    </header>
  );
}
