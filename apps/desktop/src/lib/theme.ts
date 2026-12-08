// Aparência: paleta e tema aplicados no <html> (data-palette, data-theme). "Sistema" segue o Windows e muda
// junto quando o usuário troca o tema do sistema.
import { useEffect, useState } from "react";
import { commands, type Appearance } from "./ipc/bindings";
import { t } from "./i18n";

export const DEFAULT_APPEARANCE: Appearance = { palette: "salvia", theme: "system" };

export const PALETTES: { id: Appearance["palette"]; label: string; swatch: [string, string, string] }[] = [
  { id: "salvia", label: t("Sálvia"), swatch: ["#e4e9dc", "#4a7347", "#dae8d1"] },
  { id: "floresta", label: t("Floresta"), swatch: ["#173a28", "#2f7d4f", "#e1efe6"] },
  { id: "esmeralda", label: t("Esmeralda"), swatch: ["#0f1d18", "#0e8461", "#daf0e6"] },
  { id: "classico", label: t("Clássico"), swatch: ["#f7f5f3", "#1daa61", "#d9fdd3"] },
  { id: "oceano", label: t("Oceano"), swatch: ["#e0e8f0", "#2f6fae", "#d6e6f5"] },
  { id: "ametista", label: t("Ametista"), swatch: ["#e7e2ef", "#6c4fa3", "#e3daf2"] },
  { id: "terracota", label: t("Terracota"), swatch: ["#efe4dc", "#b5562f", "#f3dccd"] },
  { id: "grafite", label: t("Grafite"), swatch: ["#e3e6ea", "#3d4a5c", "#dde2e8"] },
  { id: "rose", label: t("Rosé"), swatch: ["#efe2e7", "#b24a72", "#f3d9e3"] },
];

export function resolvedTheme(theme: Appearance["theme"], systemDark: boolean): "light" | "dark" {
  return theme === "system" ? (systemDark ? "dark" : "light") : theme;
}

export function applyAppearance(a: Appearance) {
  const dark = window.matchMedia("(prefers-color-scheme: dark)").matches;
  document.documentElement.dataset.palette = a.palette;
  document.documentElement.dataset.theme = resolvedTheme(a.theme, dark);
  void commands.syncWindowTheme(a.theme).catch(() => {});
}

/** Lê a aparência salva no núcleo, aplica e acompanha o tema do sistema. */
export function useAppearance(): [Appearance, (a: Appearance) => Promise<void>, (a: Appearance) => void] {
  const [a, setA] = useState<Appearance>(DEFAULT_APPEARANCE);
  useEffect(() => {
    void commands
      .getAppearance()
      .then((x) => setA(x as Appearance))
      .catch(() => {});
  }, []);
  useEffect(() => {
    applyAppearance(a);
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const on = () => applyAppearance(a);
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  }, [a]);
  const save = async (next: Appearance) => {
    setA(next);
    await commands.setAppearance(next);
  };
  // Só mostra (boas-vindas, antes de confirmar), sem gravar.
  return [a, save, setA];
}
