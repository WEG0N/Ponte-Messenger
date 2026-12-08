// Voltar onde parou (0.1.14): quem sai de uma conversa no meio da leitura volta, na próxima abertura, para a mesma
// mensagem (e não para o fim). Fica só neste computador, com o id e o horário da mensagem (nada do conteúdo), e
// esquece conversas paradas há mais de 30 dias. Mensagem nova não lida tem prioridade (a divisória manda).

export type Spot = { id: string; ts: number | null; at: number };

const KEY = "ponte.onde-parou";
const MAX = 200;
const TTL = 30 * 86_400_000;

function read(): Record<string, Spot> {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "{}") as unknown;
    return v && typeof v === "object" ? (v as Record<string, Spot>) : {};
  } catch {
    return {};
  }
}

/** Onde a leitura parou nesta conversa (ou nada, se estava no fim ou faz muito tempo). */
export function spotFor(jid: string, now = Date.now()): Spot | null {
  const s = read()[jid];
  return s && typeof s.id === "string" && now - s.at < TTL ? s : null;
}

/** Guarda (ou apaga, com `null`) onde a leitura parou. Mantém só as 200 conversas mais recentes. */
export function saveSpot(jid: string, spot: Omit<Spot, "at"> | null, now = Date.now()) {
  const all = read();
  if (spot) all[jid] = { ...spot, at: now };
  else delete all[jid];
  const keep = Object.entries(all)
    .filter(([, s]) => now - s.at < TTL)
    .sort((a, b) => b[1].at - a[1].at)
    .slice(0, MAX);
  try {
    localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(keep)));
  } catch {
    /* sem espaço: não é essencial */
  }
}
