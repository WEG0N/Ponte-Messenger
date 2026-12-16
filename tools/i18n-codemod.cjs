// Envolve os textos da interface em t("…") (L07), usando o compilador TypeScript para achar só o que é texto de tela.
//
// O que conta como texto:
// - texto solto no JSX (<p>Olá</p>);
// - atributos de texto (aria-label, title, placeholder, alt e as props label, hint, actionLabel, none, text);
// - strings renderizadas dentro de { } no JSX (condições, ??, ||);
// - strings passadas a setError/setNote/new Error, devolvidas em `return`, ou valores de propriedades de texto
//   (label, title, text, hint, none) e de mapas de rótulos (objetos cujos valores são todos textos).
// Só strings que parecem frase: com letra e (espaço, maiúscula, acento ou reticências), sem cara de classe CSS,
// endereço, JID ou caminho. Templates com ${…} viram t("… {0} …", { 0: expr }).
//
// Uso (de apps/desktop): node ../../tools/i18n-codemod.cjs [--dry] arquivos…
const fs = require("fs");
const path = require("path");
const ts = require(path.resolve("node_modules/typescript-api")) // TS 6: o TypeScript 7 não tem mais esta API em JS;

const TEXT_ATTRS = new Set(["aria-label", "title", "placeholder", "alt", "label", "hint", "actionLabel", "none", "text", "confirmLabel"]);
const TEXT_PROPS = new Set(["label", "title", "text", "hint", "none", "placeholder"]);
const SETTERS = new Set(["setError", "setNote", "Error", "onError", "setMessage", "alert"]);
const NON_TEXT_ATTRS = new Set(["className", "key", "type", "role", "id", "href", "src", "value", "name", "htmlFor", "accept", "rel", "target", "which", "icon", "mode", "kind"]);

function looksLikeText(s) {
  if (!/[A-Za-zÀ-ÿ]/.test(s)) return false;
  if (/^(https?:|mailto:|data:|#|\.|\/)/.test(s)) return false;
  if (/@(s\.whatsapp\.net|g\.us|lid|newsletter)/.test(s)) return false;
  if (/[\[\]]|\b(px|rem|bg-|text-|flex|grid|rounded|hover:)/.test(s) && !/[À-ÿ]/.test(s)) return false;
  if (/^[a-z0-9_.:\/-]+$/.test(s)) return false; // identificador, evento, tipo
  if (/^[A-Z0-9_]+$/.test(s)) return false; // constante
  if (/(sans-serif|serif|monospace|cursive)/.test(s)) return false; // lista de fontes CSS
  return /\s|[À-ÿ…]|^[A-ZÀ-Ý]/.test(s);
}

const q = (s) => JSON.stringify(s);

function processFile(file, dry) {
  const src = fs.readFileSync(file, "utf8");
  const sf = ts.createSourceFile(file, src, ts.ScriptTarget.Latest, true, file.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const edits = [];
  const add = (start, end, text) => edits.push({ start, end, text });

  const isTCall = (n) => n && ts.isCallExpression(n) && ts.isIdentifier(n.expression) && (n.expression.text === "t" || n.expression.text === "plural");

  function templateToT(node) {
    // `Olá ${nome}` -> t("Olá {0}", { 0: nome })
    let text = node.head.text;
    const vars = [];
    node.templateSpans.forEach((span, i) => {
      text += `{${i}}` + span.literal.text;
      vars.push(`${i}: ${span.expression.getText(sf)}`);
    });
    return { text, call: `t(${q(text)}, { ${vars.join(", ")} })` };
  }

  function wrapLiteral(node, inJsxAttr) {
    if (isTCall(node.parent)) return;
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
      if (!looksLikeText(node.text)) return;
      const call = `t(${q(node.text)})`;
      add(node.getStart(sf), node.getEnd(), inJsxAttr ? `{${call}}` : call);
    } else if (ts.isTemplateExpression(node)) {
      const { text, call } = templateToT(node);
      if (!looksLikeText(text.replace(/\{\d+\}/g, " "))) return;
      add(node.getStart(sf), node.getEnd(), inJsxAttr ? `{${call}}` : call);
    }
  }

  // Sobe pelos operadores que só repassam o valor (?:, ??, ||, &&, parênteses).
  function renderedParent(n) {
    let p = n.parent;
    let child = n;
    while (p) {
      if (ts.isParenthesizedExpression(p)) {
        child = p;
        p = p.parent;
        continue;
      }
      if (ts.isConditionalExpression(p) && (p.whenTrue === child || p.whenFalse === child)) {
        child = p;
        p = p.parent;
        continue;
      }
      if (ts.isBinaryExpression(p) && p.right === child && [ts.SyntaxKind.QuestionQuestionToken, ts.SyntaxKind.BarBarToken, ts.SyntaxKind.AmpersandAmpersandToken].includes(p.operatorToken.kind)) {
        child = p;
        p = p.parent;
        continue;
      }
      if (ts.isBinaryExpression(p) && p.left === child && [ts.SyntaxKind.QuestionQuestionToken, ts.SyntaxKind.BarBarToken].includes(p.operatorToken.kind)) {
        child = p;
        p = p.parent;
        continue;
      }
      return p;
    }
    return null;
  }

  function isLabelMap(obj) {
    // { a: "Fotos", b: "Vídeos" }: todos os valores são textos de tela.
    const vals = obj.properties.filter(ts.isPropertyAssignment).map((p) => p.initializer);
    return vals.length >= 2 && vals.every((v) => (ts.isStringLiteral(v) || ts.isNoSubstitutionTemplateLiteral(v)) && looksLikeText(v.text));
  }

  function visit(n) {
    if (ts.isJsxText(n)) {
      const raw = n.getFullText(sf);
      const core = raw.trim();
      if (core && /[A-Za-zÀ-ÿ]/.test(core) && !/^[\s·•|:,.()\-–—]+$/.test(core)) {
        const collapsed = core.replace(/\s*\n\s*/g, " ");
        const lead = raw.slice(0, raw.indexOf(core));
        const trail = raw.slice(raw.indexOf(core) + core.length);
        const start = n.getFullStart();
        add(start, start + raw.length, `${lead}{t(${q(collapsed)})}${trail}`);
      }
      return;
    }
    if (ts.isJsxAttribute(n)) {
      const name = n.name.getText(sf);
      if (NON_TEXT_ATTRS.has(name)) return; // não desce: classes e chaves ficam como estão
      const init = n.initializer;
      if (init && ts.isStringLiteral(init) && TEXT_ATTRS.has(name) && looksLikeText(init.text)) {
        add(init.getStart(sf), init.getEnd(), `{t(${q(init.text)})}`);
        return;
      }
      if (init && ts.isJsxExpression(init) && !TEXT_ATTRS.has(name)) {
        // atributos que não são texto (onClick, style…): só os setters e retornos lá dentro
        ts.forEachChild(n, visit);
        return;
      }
    }
    if (ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n) || ts.isTemplateExpression(n)) {
      const p = renderedParent(n);
      if (!p) return;
      if (ts.isJsxExpression(p)) {
        const attr = p.parent && ts.isJsxAttribute(p.parent) ? p.parent.name.getText(sf) : null;
        if (attr == null || TEXT_ATTRS.has(attr)) wrapLiteral(n, false);
        return;
      }
      if (ts.isCallExpression(p) && p.arguments.includes(n) || (ts.isCallExpression(p) && p.arguments.some((a) => a.pos <= n.pos && n.end <= a.end))) {
        const callee = ts.isIdentifier(p.expression) ? p.expression.text : ts.isPropertyAccessExpression(p.expression) ? p.expression.name.text : "";
        if (SETTERS.has(callee)) wrapLiteral(n, false);
        return;
      }
      if (ts.isNewExpression(p) && ts.isIdentifier(p.expression) && p.expression.text === "Error") {
        wrapLiteral(n, false);
        return;
      }
      if (ts.isReturnStatement(p) || ts.isArrowFunction(p)) {
        wrapLiteral(n, false);
        return;
      }
      if (ts.isPropertyAssignment(p) && p.initializer && (p.initializer === n || p.initializer.pos <= n.pos && n.end <= p.initializer.end)) {
        const key = p.name.getText(sf).replace(/["']/g, "");
        if (TEXT_PROPS.has(key) || (ts.isObjectLiteralExpression(p.parent) && isLabelMap(p.parent))) wrapLiteral(n, false);
        return;
      }
      return;
    }
    ts.forEachChild(n, visit);
  }
  visit(sf);
  if (edits.length === 0) return { file, n: 0, strings: [] };
  edits.sort((a, b) => b.start - a.start);
  let out = src;
  for (const e of edits) out = out.slice(0, e.start) + e.text + out.slice(e.end);
  // import do t
  if (!/import \{[^}]*\bt\b[^}]*\} from "[^"]*i18n"/.test(out)) {
    const rel = path.relative(path.dirname(file), path.resolve("src/lib/i18n")).replace(/\\/g, "/");
    const spec = rel.startsWith(".") ? rel : "./" + rel;
    const imports = [...out.matchAll(/^import .*;$/gm)];
    const at = imports.length ? imports[imports.length - 1].index + imports[imports.length - 1][0].length : 0;
    out = out.slice(0, at) + `\nimport { t } from "${spec}";` + out.slice(at);
  }
  if (!dry) fs.writeFileSync(file, out, "utf8");
  return { file, n: edits.length, strings: edits.map((e) => e.text) };
}

const args = process.argv.slice(2);
const dry = args.includes("--dry");
let total = 0;
for (const f of args.filter((a) => !a.startsWith("--"))) {
  const r = processFile(f, dry);
  total += r.n;
  if (r.n) console.log(`${r.n}\t${f}`);
  if (dry && process.env.SHOW) for (const s of r.strings) console.log("   ", s);
}
console.log(`total ${total}`);
