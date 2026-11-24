"""Cruza samples.csv (measure-tree.ps1) com phases.jsonl (marcos do app) e imprime estatísticas por fase.

Uso: python -I summarize.py <pasta-da-execução>
Cada fase vai do marco "início" ao marco "fim" listado em PHASES; a média descarta os 3 primeiros
segundos de cada janela para não contar a transição.
"""
import csv
import json
import statistics
import sys
from pathlib import Path

PHASES = [
    ("Janela aberta, lista inicial (ocioso)", "ui_pronta", "fim_ocioso_lista_inicial"),
    ("Após rolar 5 000 conversas (ocioso)", "lista_5000_rolada", "fim_ocioso_lista_5000"),
    ("Bandeja: WebView destruído (ocioso)", "webview_destruido", "fim_bandeja"),
    ("Janela recriada (ocioso)", "janela_recriada", "fim_ocioso_reaberta"),
]
SETTLE_MS = 3000


def main(run: Path) -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    rows = list(csv.DictReader(open(run / "samples.csv", encoding="utf-8-sig")))
    marks = {}
    for line in open(run / "phases.jsonl", encoding="utf-8"):
        m = json.loads(line)
        marks.setdefault(m["phase"], m)
    meta = json.load(open(run / "run.json", encoding="utf-8-sig"))

    print(f"Execução: {run}")
    if "ui_pronta" in marks:
        print(f"Inicialização (processo → 1ª pintura da UI): {marks['ui_pronta']['t_ms'] - meta['start_ms']} ms")
    if "janela_recriada" in marks and "fim_bandeja" in marks:
        print(f"Reabrir da bandeja (recriar WebView → 1ª pintura): {marks['janela_recriada']['t_ms'] - marks['fim_bandeja']['t_ms']} ms")
    hb0, hb1 = marks.get("webview_destruido", {}).get("heartbeat"), marks.get("fim_bandeja", {}).get("heartbeat")
    if hb0 is not None and hb1 is not None:
        print(f"Batimentos do núcleo durante a bandeja: {hb1 - hb0} (esperado ≈ 30)")
    print()
    print("| Fase | Memória privada média (MB) | Máx. (MB) | Private bytes médio (MB) | CPU média (%) | Processos |")
    print("|---|---|---|---|---|---|")
    for name, a, b in PHASES:
        if a not in marks or b not in marks:
            print(f"| {name} | — | — | — | — | marco ausente |")
            continue
        t0, t1 = marks[a]["t_ms"] + SETTLE_MS, marks[b]["t_ms"]
        sel = [r for r in rows if t0 <= int(r["t_ms"]) <= t1]
        if not sel:
            print(f"| {name} | — | — | — | — | sem amostras |")
            continue
        wsp = [float(r["ws_private_mb"]) for r in sel]
        pb = [float(r["private_mb"]) for r in sel]
        cpu = [float(r["cpu_pct"]) for r in sel]
        names = sel[-1]["names"]
        print(
            f"| {name} | {statistics.mean(wsp):.1f} | {max(wsp):.1f} | {statistics.mean(pb):.1f} | "
            f"{statistics.mean(cpu):.2f} | {sel[-1]['procs']} ({names}) |"
        )


if __name__ == "__main__":
    main(Path(sys.argv[1]))
