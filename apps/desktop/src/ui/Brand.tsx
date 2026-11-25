// Marca do Ponte: um arco de ponte sobre a água, num quadrado arredondado na cor de destaque.
export function BrandMark({ size = 36 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 40 40" aria-hidden focusable="false">
      <rect width="40" height="40" rx="11" fill="var(--accent)" />
      <path d="M7 25c3.5-8 8-12 13-12s9.5 4 13 12" fill="none" stroke="var(--on-accent)" strokeWidth="3" strokeLinecap="round" />
      <path d="M13 18.5V25M20 13v12M27 18.5V25" stroke="var(--on-accent)" strokeWidth="2.2" strokeLinecap="round" />
      <path d="M8 29.5c2 1.2 4 1.2 6 0s4-1.2 6 0 4 1.2 6 0 4-1.2 6 0" fill="none" stroke="var(--on-accent)" strokeWidth="2" strokeLinecap="round" opacity="0.7" />
    </svg>
  );
}
