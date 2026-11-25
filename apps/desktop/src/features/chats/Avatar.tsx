import { avatarHue, initials } from "../../lib/format";
import { Icon } from "../../ui/Icon";

// Fotos de perfil chegam na Fase 6 (mídia); até lá, iniciais (ou ícone de grupo) sobre uma cor estável por conversa.
export function Avatar({ id, name, size = 44, group = false }: { id: string; name: string; size?: number; group?: boolean }) {
  const hue = avatarHue(id);
  return (
    <div
      aria-hidden
      className="avatar flex shrink-0 items-center justify-center rounded-full font-semibold"
      style={{ width: size, height: size, fontSize: Math.round(size * 0.36), ["--h" as string]: hue }}
    >
      {group ? <Icon name="contacts" size={Math.round(size * 0.5)} /> : initials(name)}
    </div>
  );
}
