// Cartões da mensagem (C24, C25): o endereço do mapa (o mesmo que o núcleo monta) e a escolha de contatos.

/** OpenStreetMap com o marcador na posição (milionésimos de grau). */
export function mapUrl(latE6: number, lngE6: number): string {
  const lat = (latE6 / 1e6).toFixed(6);
  const lng = (lngE6 / 1e6).toFixed(6);
  return `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lng}#map=16/${lat}/${lng}`;
}

/** Máximo de contatos num envio, como no núcleo. */
export const MAX_CONTACTS = 50;

/** Marca ou desmarca um contato, respeitando o máximo. */
export function togglePick(picked: string[], jid: string): string[] {
  if (picked.includes(jid)) return picked.filter((j) => j !== jid);
  return picked.length >= MAX_CONTACTS ? picked : [...picked, jid];
}
