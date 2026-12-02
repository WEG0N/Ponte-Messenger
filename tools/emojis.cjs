// Gera o catálogo completo de emojis do seletor (C28) a partir do emojibase-data (MIT; anotações do CLDR, licença
// Unicode): todos os emojis do padrão, na ordem e nas categorias do Unicode, com as palavras de busca em português e
// inglês e as variações de tom de pele. O pacote é só dependência de desenvolvimento: o app leva só este JSON.
// Uso (de apps/desktop): node ../../tools/emojis.cjs
const fs = require("fs");
const path = require("path");

// O pacote está instalado em apps/desktop (dependência de desenvolvimento do app).
const app = path.join(__dirname, "..", "apps", "desktop");
const req = require("module").createRequire(path.join(app, "package.json"));
const pt = req("emojibase-data/pt/compact.json");
const en = req("emojibase-data/en/compact.json");
const OUT = path.join(app, "src", "generated", "emojis.json");

// Grupos do Unicode → categorias do seletor (o grupo 2, "componentes", são só os tons e cabelos soltos).
const GROUPS = { 0: "smileys", 1: "people", 3: "nature", 4: "food", 5: "travel", 6: "activities", 7: "objects", 8: "symbols", 9: "flags" };

const fold = (s) => s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
const words = (e) => [e?.label ?? "", ...(e?.tags ?? [])].join(" ");
const byHex = new Map(en.map((e) => [e.hexcode, e]));

// Tom de pele de cada variação: 1 (clara) a 5 (escura); combinações com tons diferentes ficam de fora.
const TONES = ["1F3FB", "1F3FC", "1F3FD", "1F3FE", "1F3FF"];
function skinsOf(e) {
  if (!e.skins) return undefined;
  const out = [];
  for (const s of e.skins) {
    const found = s.hexcode.split("-").filter((h) => TONES.includes(h));
    if (found.length === 0 || found.some((h) => h !== found[0])) continue;
    const i = TONES.indexOf(found[0]);
    if (!out[i]) out[i] = s.unicode;
  }
  return out.length === 5 && out.every(Boolean) ? out : undefined;
}

const cats = Object.fromEntries(Object.values(GROUPS).map((id) => [id, []]));
for (const e of [...pt].sort((a, b) => (a.order ?? 0) - (b.order ?? 0))) {
  const id = GROUPS[e.group];
  if (!id) continue;
  const w = [...new Set(fold(`${words(e)} ${words(byHex.get(e.hexcode))}`).split(/[\s:,]+/).filter(Boolean))].join(" ");
  const skins = skinsOf(e);
  cats[id].push(skins ? [e.unicode, w, skins] : [e.unicode, w]);
}

const json = JSON.stringify(Object.entries(cats));
fs.writeFileSync(OUT, json + "\n");
const total = Object.values(cats).reduce((n, l) => n + l.length, 0);
console.log(`${total} emojis em ${Object.keys(cats).length} categorias -> ${OUT} (${(json.length / 1024).toFixed(0)} KB)`);
