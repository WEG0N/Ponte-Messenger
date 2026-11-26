"""Gera a lista de licenças de terceiros (L11) para a tela "Sobre".

Fontes:
- Rust: o grafo de dependências normais do `ponte-desktop` no Windows, pelo `cargo metadata --offline` (sem rede).
- Interface: as dependências de produção do `package.json`, com as dependências delas, lidas do `node_modules`.

Saída: `apps/desktop/src/generated/licenses.json`, com nome, versão, licença e endereço de cada componente.
Uso: python tools/licenses.py  (rodar de novo quando as dependências mudarem; o teste da interface confere a lista)
"""

import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "apps", "desktop", "src", "generated", "licenses.json")


def rust():
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--offline", "--filter-platform", "x86_64-pc-windows-msvc"],
            cwd=ROOT,
            check=True,
            capture_output=True,
        ).stdout
    )
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    start = next(p["id"] for p in meta["packages"] if p["name"] == "ponte-desktop")
    seen, todo = set(), [start]
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            # Só o que entra no programa: nem dependências de teste nem de build.
            if any(k.get("kind") is None for k in d["dep_kinds"]):
                todo.append(d["pkg"])
    out = []
    for i in seen:
        p = pkgs[i]
        if p["source"] is None:  # nossos crates e o código vendorizado aparecem pelo nome do projeto
            if not p["name"].startswith("ponte"):
                out.append(entry(p["name"], p["version"], p.get("license") or "ver o repositório", p.get("repository")))
            continue
        out.append(entry(p["name"], p["version"], p.get("license") or p.get("license_file") or "?", p.get("repository")))
    return out


def entry(name, version, license, url):
    return {"name": name, "version": version, "license": license, "url": url or ""}


def npm():
    base = os.path.join(ROOT, "apps", "desktop")
    with open(os.path.join(base, "package.json"), encoding="utf-8") as f:
        deps = list(json.load(f).get("dependencies", {}))
    seen, out = set(), []
    while deps:
        d = deps.pop()
        if d in seen:
            continue
        seen.add(d)
        path = os.path.join(base, "node_modules", *d.split("/"), "package.json")
        if not os.path.exists(path):
            print(f"aviso: {d} não está no node_modules", file=sys.stderr)
            continue
        with open(path, encoding="utf-8") as f:
            pj = json.load(f)
        repo = pj.get("repository")
        if isinstance(repo, dict):
            repo = repo.get("url")
        out.append(entry(d, pj.get("version", "?"), pj.get("license") or "?", repo))
        deps.extend(pj.get("dependencies", {}))
    return out


def main():
    data = {
        "rust": sorted(rust(), key=lambda e: (e["name"], e["version"])),
        "web": sorted(npm(), key=lambda e: e["name"]),
    }
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, ensure_ascii=False, indent=0)
        f.write("\n")
    print(f"{len(data['rust'])} componentes Rust, {len(data['web'])} da interface -> {OUT}")


if __name__ == "__main__":
    main()
