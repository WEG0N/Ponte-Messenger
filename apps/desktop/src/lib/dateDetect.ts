// Data vira compromisso (0.1.14): acha na mensagem datas com horário ("amanhã às 15h", "12/12 às 9h30",
// "sexta às 10:00", "dia 20 às 8h") e devolve o momento em hora local, para "Adicionar à agenda".
// Só datas com horário viram compromisso (data sozinha é comum demais em conversa, como "nasceu em 12/03").

export type Found = { start: Date; text: string };

const WEEKDAYS: Record<string, number> = {
  domingo: 0,
  segunda: 1,
  "terça": 2,
  terca: 2,
  quarta: 3,
  quinta: 4,
  sexta: 5,
  "sábado": 6,
  sabado: 6,
};

// "às 15h", "as 15:30", "às 9h30", "15h", "às 15 horas", "3pm".
const TIME = String.raw`(?:(?:às|as|a partir das|das)\s*)?(\d{1,2})(?:(?::|h)(\d{2})|\s*(?:h|hs|horas?)\b)(?!\d)`;

function at(base: Date, h: number, min: number): Date | null {
  if (h > 23 || min > 59) return null;
  const d = new Date(base.getFullYear(), base.getMonth(), base.getDate(), h, min, 0, 0);
  return d;
}

/** Primeira data com horário na mensagem, relativa a `now` (quando a mensagem chegou). */
export function findDate(text: string, now: Date): Found | null {
  const lower = text.toLowerCase();
  const tests: [RegExp, (m: RegExpExecArray) => Date | null][] = [
    // 12/12 às 9h, 12/12/2026 às 9h30, 12-12 às 9:00
    [
      new RegExp(String.raw`\b(\d{1,2})[/.-](\d{1,2})(?:[/.-](\d{2,4}))?\b[^\d\n]{0,12}?` + TIME, "i"),
      (m) => {
        const day = Number(m[1]);
        const month = Number(m[2]) - 1;
        let year = m[3] ? Number(m[3]) : now.getFullYear();
        if (year < 100) year += 2000;
        if (month > 11 || day < 1 || day > 31) return null;
        let d = new Date(year, month, day);
        if (d.getMonth() !== month) return null;
        // Sem ano e já passou faz tempo: é do ano que vem.
        if (!m[3] && d.getTime() < now.getTime() - 30 * 86_400_000) d = new Date(year + 1, month, day);
        return at(d, Number(m[4]), Number(m[5] ?? 0));
      },
    ],
    // hoje / amanhã / depois de amanhã às 15h
    [
      new RegExp(String.raw`\b(depois de amanh[ãa]|amanh[ãa]|hoje)(?!\p{L})[^\d\n]{0,12}?` + TIME, "iu"),
      (m) => {
        const w = m[1]!;
        const add = w.startsWith("depois") ? 2 : w.startsWith("amanh") ? 1 : 0;
        const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() + add);
        return at(d, Number(m[2]), Number(m[3] ?? 0));
      },
    ],
    // sexta(-feira) às 10h → a próxima sexta (hoje conta se o horário ainda não passou)
    [
      new RegExp(String.raw`\b(domingo|segunda|ter[çc]a|quarta|quinta|sexta|s[áa]bado)(?:-feira)?(?!\p{L})[^\d\n]{0,12}?` + TIME, "iu"),
      (m) => {
        const want = WEEKDAYS[m[1]!.toLowerCase()];
        if (want == null) return null;
        let add = (want - now.getDay() + 7) % 7;
        let d = at(new Date(now.getFullYear(), now.getMonth(), now.getDate() + add), Number(m[2]), Number(m[3] ?? 0));
        if (d && d.getTime() <= now.getTime()) {
          add += 7;
          d = at(new Date(now.getFullYear(), now.getMonth(), now.getDate() + add), Number(m[2]), Number(m[3] ?? 0));
        }
        return d;
      },
    ],
    // dia 20 às 8h → dia 20 deste mês (ou do próximo, se já passou)
    [
      new RegExp(String.raw`\bdia (\d{1,2})\b[^\d\n]{0,12}?` + TIME, "i"),
      (m) => {
        const day = Number(m[1]);
        if (day < 1 || day > 31) return null;
        let d = new Date(now.getFullYear(), now.getMonth(), day);
        if (d.getDate() !== day) return null;
        if (d.getTime() < new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()) {
          d = new Date(now.getFullYear(), now.getMonth() + 1, day);
          if (d.getDate() !== day) return null;
        }
        return at(d, Number(m[2]), Number(m[3] ?? 0));
      },
    ],
  ];
  let best: Found | null = null;
  let bestAt = Infinity;
  for (const [re, make] of tests) {
    const m = re.exec(lower);
    if (!m || m.index >= bestAt) continue;
    const start = make(m);
    if (start) {
      best = { start, text: text.slice(m.index, m.index + m[0].length) };
      bestAt = m.index;
    }
  }
  return best;
}

/** "20261212T093000" (hora local, sem fuso: o calendário usa o fuso do computador). */
export function icsStamp(d: Date): string {
  const p = (n: number, w = 2) => String(n).padStart(w, "0");
  return `${p(d.getFullYear(), 4)}${p(d.getMonth() + 1)}${p(d.getDate())}T${p(d.getHours())}${p(d.getMinutes())}00`;
}
