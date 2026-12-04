// Gera src/styles/emoji-font.css: a fonte de emoji Noto Color Emoji (OFL-1.1, do pacote @fontsource) só no formato
// woff2 (o WebView2 não precisa do woff antigo, que somaria 14 MB ao app). Cada parte da fonte cobre uma faixa do
// Unicode e só carrega quando um emoji dela aparece na tela.
// Uso (de apps/desktop): node ../../tools/emoji-font.cjs
const fs = require("fs");
const path = require("path");

const app = path.join(__dirname, "..", "apps", "desktop");
const pkg = path.join(app, "node_modules", "@fontsource", "noto-color-emoji");
const src = fs.readFileSync(path.join(pkg, "index.css"), "utf8");
const out = path.join(app, "src", "styles", "emoji-font.css");

let n = 0;
const css = src
  // Só o woff2, com o caminho visto de src/styles/.
  .replace(/src: url\(\.\/files\/([^)]+\.woff2)\) format\('woff2'\), url\([^)]+\.woff\) format\('woff'\);/g, (_, f) => {
    n++;
    return `src: url("../../node_modules/@fontsource/noto-color-emoji/files/${f}") format("woff2");`;
  });
if (n === 0 || /\.woff\)/.test(css)) throw new Error("formato do index.css do @fontsource mudou");
const head =
  "/* Gerado por tools/emoji-font.cjs: não editar à mão. Noto Color Emoji (Copyright 2021 Google Inc.), licença\n" +
  "   SIL Open Font License 1.1 (veja NOTICE). Todos os emojis e bandeiras, iguais em qualquer Windows. */\n";
fs.writeFileSync(out, head + css);
console.log(`${n} partes da fonte -> ${out}`);
