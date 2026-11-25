// Barra de título própria (no lugar da moldura do Windows), na cor do tema. Arrastar move a janela, clique duplo
// maximiza, e os botões chamam as ações reais da janela.
import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { BrandMark } from "./Brand";

const win = () => getCurrentWindow();

function CaptionButton({ label, onClick, danger, children }: { label: string; onClick: () => void; danger?: boolean; children: React.ReactNode }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={`flex h-full w-[46px] items-center justify-center text-muted transition-colors ${
        danger ? "hover:bg-[#c42b1c] hover:text-white" : "hover:bg-text/10 hover:text-text"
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
    <header className={`flex h-[34px] shrink-0 select-none items-stretch ${workspace ? "bg-surface" : "bg-bg"}`} data-tauri-drag-region>
      <div
        className={`flex items-center gap-2 pl-3 ${workspace ? "w-[68px] justify-center bg-rail pl-0" : ""}`}
        data-tauri-drag-region
      >
        <span className="pointer-events-none">
          <BrandMark size={18} />
        </span>
      </div>
      <div className="flex flex-1 items-center px-3 text-xs text-muted" data-tauri-drag-region>
        <span className="pointer-events-none">Ponte Messenger</span>
      </div>
      <div className="flex items-stretch">
        <CaptionButton label="Minimizar" onClick={() => void win().minimize()}>
          <svg {...svg} aria-hidden>
            <path d="M0 5.5h10" />
          </svg>
        </CaptionButton>
        <CaptionButton label={maximized ? "Restaurar" : "Maximizar"} onClick={() => void win().toggleMaximize()}>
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
        <CaptionButton label="Fechar (continua na bandeja)" danger onClick={() => void win().close()}>
          <svg {...svg} aria-hidden>
            <path d="M0.5 0.5l9 9M9.5 0.5l-9 9" />
          </svg>
        </CaptionButton>
      </div>
    </header>
  );
}
