// Converte o CHANGELOG.md em dados para a janela "O que há de novo" (Fase 14b): uma lista de { version, notes }, da
// mais nova para a mais antiga. Roda na compilação da interface (npm run build), então as notas do app e as da
// publicação (tools/release.ps1) saem do mesmo arquivo.
// Uso (de apps/desktop): node ../../tools/changelog.cjs
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "..");
const src = fs.readFileSync(path.join(root, "CHANGELOG.md"), "utf8").replace(/\r\n/g, "\n");
const out = [];
const re = /^## (\d+\.\d+\.\d+)[^\n]*\n([\s\S]*?)(?=^## |(?![\s\S]))/gm;
// Depois de "<!-- en -->", a mesma seção em inglês (sem ela, o inglês mostra o português).
for (const m of src.matchAll(re)) {
  const [pt, en] = m[2].split("<!-- en -->");
  out.push({ version: m[1], notes: pt.trim(), notes_en: (en ?? pt).trim() });
}
if (out.length === 0) throw new Error("CHANGELOG.md sem seções ## x.y.z");
const dest = path.join(root, "apps", "desktop", "src", "generated", "changelog.json");
fs.writeFileSync(dest, JSON.stringify(out, null, 1) + "\n", "utf8");
console.log(`${out.length} versões -> ${dest}`);
