// Enviar localização (0.1.14): coordenadas coladas à mão ou tiradas de um link de mapa.

export type Coords = { lat: number; lng: number };

const valid = (lat: number, lng: number): Coords | null =>
  Number.isFinite(lat) && Number.isFinite(lng) && Math.abs(lat) <= 90 && Math.abs(lng) <= 180 ? { lat, lng } : null;

/**
 * Lê coordenadas de "-23.55, -46.63", "-23,55 -46,63" (vírgula decimal com espaço separando), "geo:-23.55,-46.63",
 * links do Google Maps ("@-23.55,-46.63,17z" ou "?q=-23.55,-46.63") e do OpenStreetMap ("mlat=…&mlon=…").
 */
export function parseCoords(input: string): Coords | null {
  const s = input.trim();
  if (!s) return null;
  const osm = /[?&]mlat=(-?\d+(?:\.\d+)?)&mlon=(-?\d+(?:\.\d+)?)/.exec(s);
  if (osm) return valid(Number(osm[1]), Number(osm[2]));
  const at = /@(-?\d+(?:\.\d+)?),(-?\d+(?:\.\d+)?)/.exec(s);
  if (at) return valid(Number(at[1]), Number(at[2]));
  const q = /[?&](?:q|query|ll)=(-?\d+(?:\.\d+)?)(?:,|%2C)\s*(-?\d+(?:\.\d+)?)/i.exec(s);
  if (q) return valid(Number(q[1]), Number(q[2]));
  const plain = s.replace(/^geo:/i, "");
  // Ponto decimal: "lat, lng" ou "lat lng".
  const dot = /^(-?\d+(?:\.\d+)?)\s*[,;\s]\s*(-?\d+(?:\.\d+)?)$/.exec(plain);
  if (dot) return valid(Number(dot[1]), Number(dot[2]));
  // Vírgula decimal: "-23,55 -46,63" ou "-23,55; -46,63".
  const comma = /^(-?\d+(?:,\d+)?)\s*[;\s]\s*(-?\d+(?:,\d+)?)$/.exec(plain);
  if (comma) return valid(Number(comma[1]!.replace(",", ".")), Number(comma[2]!.replace(",", ".")));
  return null;
}

/** "-23.550500, -46.633300" (6 casas, o que o WhatsApp guarda). */
export const formatCoords = (c: Coords) => `${c.lat.toFixed(6)}, ${c.lng.toFixed(6)}`;

/** Endereço do mapa (OpenStreetMap) para conferir no navegador antes de enviar. */
export const mapLink = (c: Coords) =>
  `https://www.openstreetmap.org/?mlat=${c.lat.toFixed(6)}&mlon=${c.lng.toFixed(6)}#map=16/${c.lat.toFixed(6)}/${c.lng.toFixed(6)}`;
