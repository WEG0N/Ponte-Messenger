// Lista as chaves de tradução (os textos em português passados a t() e plural()) e atualiza o catálogo inglês:
// mantém as traduções existentes, acrescenta as novas com valor vazio e tira as que não são mais usadas.
// Uso (de apps/desktop): node ../../tools/i18n-extract.cjs [--check]
const fs = require("fs");
const path = require("path");
const ts = require(path.resolve("node_modules/typescript-api")) // TS 6: o TypeScript 7 não tem mais esta API em JS;

function walk(dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (!["ipc", "generated", "locales"].includes(e.name)) walk(p, out);
    } else if (/\.(ts|tsx)$/.test(e.name) && !/\.test\./.test(e.name)) out.push(p);
  }
  return out;
}

function keysOf(file) {
  const src = fs.readFileSync(file, "utf8");
  const sf = ts.createSourceFile(file, src, ts.ScriptTarget.Latest, true, file.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const keys = [];
  const visit = (n) => {
    if (ts.isCallExpression(n) && ts.isIdentifier(n.expression)) {
      const name = n.expression.text;
      const lits = name === "t" ? n.arguments.slice(0, 1) : name === "plural" ? n.arguments.slice(1, 3) : [];
      for (const a of lits) if (ts.isStringLiteral(a) || ts.isNoSubstitutionTemplateLiteral(a)) keys.push(a.text);
    }
    ts.forEachChild(n, visit);
  };
  visit(sf);
  return keys;
}

const keys = [...new Set(walk(path.resolve("src")).flatMap(keysOf))].sort((a, b) => a.localeCompare(b, "pt-BR"));
const file = path.resolve("src/locales/en.json");
const old = JSON.parse(fs.readFileSync(file, "utf8"));
const next = Object.fromEntries(keys.map((k) => [k, old[k] ?? ""]));
const missing = keys.filter((k) => !next[k]);
if (process.argv.includes("--check")) {
  console.log(`${keys.length} chaves, ${missing.length} sem tradução`);
  process.exit(missing.length ? 1 : 0);
}
fs.writeFileSync(file, JSON.stringify(next, null, 1) + "\n", "utf8");
console.log(`${keys.length} chaves (${missing.length} sem tradução) -> ${file}`);
