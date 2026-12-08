// Exportar participantes do grupo para planilha (0.1.14): nome, telefone e papel num CSV que abre direto no Excel.
// Separador ";" e marca UTF-8 no começo (o Excel em português espera assim e mostra os acentos certos). Células que
// começam com = + - @ ganham um apóstrofo, para o Excel não as tratar como fórmula.

export type MemberRow = { name: string; phone?: string | null; role: "member" | "admin" | "super_admin"; me: boolean };

function cell(v: string): string {
  const safe = /^[=+\-@\t\r]/.test(v) ? `'${v}` : v;
  return /[;"\n\r]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
}

export function membersCsv(
  members: MemberRow[],
  labels: { name: string; phone: string; role: string; admin: string; creator: string; member: string; you: string },
): string {
  const role = (m: MemberRow) => (m.role === "super_admin" ? labels.creator : m.role === "admin" ? labels.admin : labels.member);
  const rows = [
    [labels.name, labels.phone, labels.role],
    ...[...members]
      .sort((a, b) => Number(b.me) - Number(a.me) || a.name.localeCompare(b.name))
      // Telefone sem o "+" do começo: o Excel leria "+55…" como conta.
      .map((m) => [m.me ? `${m.name} (${labels.you})` : m.name, (m.phone ?? "").replace(/^\+/, ""), role(m)]),
  ];
  return String.fromCharCode(0xfeff) + rows.map((r) => r.map(cell).join(";")).join("\r\n") + "\r\n";
}
