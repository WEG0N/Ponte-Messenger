import { avatarHue, initials } from "../../lib/format";

// Fotos de perfil chegam na Fase 6 (mídia); até lá, iniciais com cor estável por conversa.
export function Avatar({ id, name, size = 44 }: { id: string; name: string; size?: number }) {
  return (
    <div
      aria-hidden
      className="flex shrink-0 items-center justify-center rounded-full text-sm font-semibold text-white"
      style={{ width: size, height: size, background: `hsl(${avatarHue(id)} 45% 45%)` }}
    >
      {initials(name)}
    </div>
  );
}
