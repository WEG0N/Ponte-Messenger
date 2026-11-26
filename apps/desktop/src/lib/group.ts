// Grupos (Fase 8): textos derivados dos dados do grupo, sem IO (testados em group.test.ts).
import type { GroupView, MemberView } from "./ipc/bindings";
import { t } from "./i18n";

/** Subtítulo do cabeçalho da conversa: nomes dos participantes, como no app oficial ("Ana, Bia, Você"). */
export function memberSummary(g: GroupView | null, max = 6): string {
  if (!g) return t("Grupo");
  if (g.my_role == null) return t("Você não participa mais deste grupo");
  const others = g.members.filter((m) => !m.me).map((m) => m.name);
  const shown = others.slice(0, max);
  const rest = others.length - shown.length;
  const parts = [...shown, ...(rest > 0 ? [t("mais {0}", { 0: rest })] : []), t("Você")];
  return parts.join(", ");
}

/** Por que esta conta não pode enviar neste grupo (`null` = pode). */
export function sendBlockedReason(g: GroupView | null): string | null {
  if (!g || g.can_send) return null;
  if (g.my_role == null)
    return t("Você não pode enviar mensagens para este grupo porque não é mais participante.");
  return t("Só administradores podem enviar mensagens neste grupo.");
}

export function roleLabel(m: MemberView): string | null {
  if (m.role === "super_admin") return t("Criador do grupo");
  if (m.role === "admin") return t("Admin do grupo");
  return null;
}

/** Filtra participantes por nome ou número (sem acentos, sem diferenciar maiúsculas). */
export function filterMembers(ms: MemberView[], query: string): MemberView[] {
  const fold = (s: string) =>
    s
      .normalize("NFD")
      .replace(/\p{Diacritic}/gu, "")
      .toLowerCase();
  const q = fold(query.trim());
  if (!q) return ms;
  const digits = q.replace(/\D/g, "");
  return ms.filter(
    (m) =>
      fold(m.name).includes(q) ||
      (digits.length > 0 &&
        (m.phone ?? "").replace(/\D/g, "").includes(digits)),
  );
}
