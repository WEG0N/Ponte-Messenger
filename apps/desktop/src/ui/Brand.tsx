// Marca do Ponte: um balão de conversa em forma de "P" (a perna da letra é a ponta do balão), num quadrado arredondado
// na cor de destaque. O mesmo desenho gera os ícones do Windows (tools/make-icon.ps1).
export function BrandMark({ size = 36 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 40 40" aria-hidden focusable="false">
      <rect width="40" height="40" rx="11" fill="var(--accent)" />
      <path
        fill="var(--on-accent)"
        fillRule="evenodd"
        d="M14 8H21A8 8 0 0 1 21 24H17V31.5L10.5 34L12 30.5V10A2 2 0 0 1 14 8ZM17 12.5H21A3.5 3.5 0 0 1 21 19.5H17Z"
      />
    </svg>
  );
}
