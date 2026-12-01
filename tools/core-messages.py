"""Lista as mensagens que o núcleo (Rust) mostra ao usuário, para a interface traduzir (L07).

Procura, fora dos módulos de teste, as mensagens de erro: `#[error("…")]`, `Err("…")`, `Rejected("…")`,
`ok_or("…")`, `format!("…")` dentro de `Err`/`Rejected` e os textos de avisos e títulos fixos marcados com o
comentário `// texto da interface` na linha. Cada `{…}` vira um marcador (`{0}`, `{1}`…), na ordem em que aparece.

Saída: apps/desktop/src/generated/core-messages.json (lista ordenada). A interface casa a mensagem recebida com essa
lista (`errorText`) e o teste confere que todas têm tradução.
Uso: python tools/core-messages.py
"""

import glob
import json
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "apps", "desktop", "src", "generated", "core-messages.json")

STR = r'"((?:[^"\\]|\\.)*)"'
PATTERNS = [
    r"#\[error\(" + STR,
    r"\bErr\(\s*" + STR,
    r"\bRejected\(\s*" + STR,
    r"\bok_or\(\s*" + STR,
    r"\bok_or_else\(\s*\|\|\s*" + STR,
    r"\bErr\(\s*format!\(\s*" + STR,
    r"\bRejected\(\s*format!\(\s*" + STR,
    r"\bmap_err\(\s*\|_\|\s*" + STR,
    r"\bthrow_ui\(\s*" + STR,
]
# Uma linha só: senão o fim de uma aspa anterior vira o começo de um "texto" que atravessa linhas.
MARKED = re.compile(r'"((?:[^"\\\n]|\\.)*)"[^\n]*//\s*texto da interface')


def files():
    out = glob.glob(os.path.join(ROOT, "apps", "desktop", "src-tauri", "src", "*.rs"))
    out += glob.glob(os.path.join(ROOT, "crates", "*", "src", "**", "*.rs"), recursive=True)
    return [f for f in out if os.sep + "tests" + os.sep not in f]


def holes(msg):
    """`falha {0}` / `espere {} s` / `{e}` → marcadores numerados."""
    n = 0

    def rep(_m):
        nonlocal n
        n += 1
        return "{" + str(n - 1) + "}"

    return re.sub(r"\{[^{}]*\}", rep, msg.replace("{{", "\x00").replace("}}", "\x01")).replace("\x00", "{").replace("\x01", "}")


def main():
    found = set()
    for f in files():
        with open(f, encoding="utf-8") as h:
            src = h.read().split("#[cfg(test)]")[0]
        for p in PATTERNS:
            for m in re.finditer(p, src):
                found.add(m.group(1))
        for m in MARKED.finditer(src):
            found.add(m.group(1))
    msgs = sorted(
        {holes(json.loads('"' + v + '"')) for v in found if re.search(r"[a-zà-ú]", v) and " " in v},
        key=str.lower,
    )
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as h:
        json.dump(msgs, h, ensure_ascii=False, indent=0)
        h.write("\n")
    print(f"{len(msgs)} mensagens do núcleo -> {OUT}")


if __name__ == "__main__":
    main()
