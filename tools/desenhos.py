"""Gera o ladrilho (apps/desktop/src/styles/desenhos.svg) do papel de parede "Desenhos" do Ponte: ícones de traço próprios, girados e espalhados.
O SVG é usado como máscara (só a forma importa); a cor vem do tema."""
import os, random

ICONS = {
    "balao": '<path d="M4 5h16v10H10l-4 4v-4H4z"/><path d="M8 9h8M8 12h5"/>',
    "coracao": '<path d="M12 20s-7-4.5-7-10a4 4 0 0 1 7-2.5A4 4 0 0 1 19 10c0 5.5-7 10-7 10z"/>',
    "estrela": '<path d="M12 3l2.6 5.6 6.1.7-4.5 4.2 1.2 6L12 16.6 6.6 19.5l1.2-6L3.3 9.3l6.1-.7z"/>',
    "folha": '<path d="M5 19C5 10 11 5 20 5c0 9-5 15-14 15z"/><path d="M5 19l8-8"/>',
    "ponte": '<path d="M2 16h20M4 16c2-6 14-6 16 0M8 16v-3.2M12 16v-4.4M16 16v-3.2"/>',
    "aviao": '<path d="M3 11l18-7-7 18-3-7z"/><path d="M11 15l10-11"/>',
    "nota": '<path d="M9 18V6l10-2v12"/><circle cx="7" cy="18" r="2"/><circle cx="17" cy="16" r="2"/>',
    "nuvem": '<path d="M7 18h10a4 4 0 0 0 0-8 6 6 0 0 0-11 1.5A3.3 3.3 0 0 0 7 18z"/>',
    "sol": '<circle cx="12" cy="12" r="4"/><path d="M12 3v2.5M12 18.5V21M3 12h2.5M18.5 12H21M5.6 5.6l1.8 1.8M16.6 16.6l1.8 1.8M5.6 18.4l1.8-1.8M16.6 7.4l1.8-1.8"/>',
    "cafe": '<path d="M5 9h11v5a5 5 0 0 1-5 5h-1a5 5 0 0 1-5-5z"/><path d="M16 10.5h1.5a2 2 0 0 1 0 4H16M8.5 4.5c-.6.8.6 1.6 0 2.4M11.5 4.5c-.6.8.6 1.6 0 2.4"/>',
    "sorriso": '<circle cx="12" cy="12" r="8"/><path d="M8.5 13.5a4 4 0 0 0 7 0"/><path d="M9.5 9.8v.4M14.5 9.8v.4"/>',
    "flor": '<circle cx="12" cy="12" r="2"/><circle cx="12" cy="6.5" r="3"/><circle cx="12" cy="17.5" r="3"/><circle cx="6.5" cy="12" r="3"/><circle cx="17.5" cy="12" r="3"/>',
    "envelope": '<rect x="3" y="6" width="18" height="12" rx="1.5"/><path d="M3.5 7l8.5 6 8.5-6"/>',
    "pino": '<path d="M12 21s-6-6-6-11a6 6 0 0 1 12 0c0 5-6 11-6 11z"/><circle cx="12" cy="10" r="2"/>',
    "camera": '<rect x="3" y="7" width="18" height="12" rx="2"/><path d="M8 7l2-3h4l2 3"/><circle cx="12" cy="13" r="3.2"/>',
    "guarda_chuva": '<path d="M3 12a9 9 0 0 1 18 0z"/><path d="M12 12v6a2 2 0 0 1-4 0"/>',
    "tiques": '<path d="M2.5 13l4 4 8-9M10.5 16l1 1 8-9"/>',
    "lua": '<path d="M19 14.5A7.5 7.5 0 1 1 9.5 5a6 6 0 0 0 9.5 9.5z"/>',
    "brilho": '<path d="M12 4v5M12 15v5M4 12h5M15 12h5"/>',
    "presente": '<rect x="4" y="10" width="16" height="10" rx="1"/><path d="M3 7h18v3H3zM12 7v13M12 7c-2-4-6-3-5 0M12 7c2-4 6-3 5 0"/>',
}

SIZE = 320
random.seed(11)
# Pontos espalhados com distância mínima, medida "dando a volta" no ladrilho (ele se repete).
def dist(a, b):
    dx = min(abs(a[0] - b[0]), SIZE - abs(a[0] - b[0]))
    dy = min(abs(a[1] - b[1]), SIZE - abs(a[1] - b[1]))
    return (dx * dx + dy * dy) ** 0.5
pts = []
tries = 0
while len(pts) < 34 and tries < 20000:
    tries += 1
    q = (random.uniform(0, SIZE), random.uniform(0, SIZE))
    if all(dist(q, o) >= 50 for o in pts):
        pts.append(q)
names = list(ICONS) * 2
random.shuffle(names)
parts = []
for (x, y), name in zip(pts, names):
    rot = random.uniform(-32, 32)
    scale = random.uniform(0.95, 1.3)
    h = 12 * scale
    # Cópias do outro lado quando o desenho encosta na borda: nada fica cortado na emenda.
    for ox in (-SIZE, 0, SIZE):
        for oy in (-SIZE, 0, SIZE):
            cx, cy = x + ox, y + oy
            if -20 <= cx <= SIZE + 20 and -20 <= cy <= SIZE + 20:
                parts.append(
                    f'<g transform="translate({cx - h:.1f} {cy - h:.1f}) rotate({rot:.0f} {h:.1f} {h:.1f}) scale({scale:.2f})">{ICONS[name]}</g>'
                )
dots = []
for k in range(26):
    q = (random.uniform(0, SIZE), random.uniform(0, SIZE))
    if all(dist(q, o) >= 20 for o in pts):
        dots.append(f'<circle cx="{q[0]:.1f}" cy="{q[1]:.1f}" r="1.3"/>')

svg = (
    f'<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}" viewBox="0 0 {SIZE} {SIZE}">'
    '<g fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">'
    + "".join(parts)
    + '</g><g fill="#000">' + "".join(dots) + "</g></svg>\n"
)
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "apps", "desktop", "src", "styles", "desenhos.svg")
open(out, "w", encoding="utf-8", newline="\n").write(svg)
print(len(svg), "bytes")
