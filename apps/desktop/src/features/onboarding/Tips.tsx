// Dicas da primeira abertura (rodada 0.1.12): alguns cartões na tela vazia; cada um some ao ser fechado, e
// "Entendi" fecha todos. A escolha fica guardada neste computador.
import { useState } from "react";
import { t } from "../../lib/i18n";
import { Icon, type IconName } from "../../ui/Icon";

export const TIPS_KEY = "ponte.dicas.v1";

export type Tip = { id: string; icon: IconName; title: string; text: string };

export function allTips(): Tip[] {
  return [
    { id: "switch", icon: "search", title: t("Vá direto a uma conversa"), text: t("Ctrl+K abre a busca rápida: digite parte do nome e Enter.") },
    { id: "drop", icon: "attach", title: t("Arraste arquivos"), text: t("Solte fotos e documentos em cima da conversa para enviar, ou cole uma imagem com Ctrl+V.") },
    { id: "star", icon: "star", title: t("Guarde o que importa"), text: t("Favorite uma mensagem pelo menu dela e encontre todas pela estrela no topo da lista.") },
    { id: "keys", icon: "info", title: t("Atalhos"), text: t("Ctrl+/ mostra todos os atalhos de teclado.") },
  ];
}

/** Dicas ainda não fechadas. */
export function pendingTips(closed: readonly string[]): Tip[] {
  return allTips().filter((x) => !closed.includes(x.id));
}

function readClosed(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(TIPS_KEY) ?? "[]") as unknown;
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

export function Tips() {
  const [closed, setClosed] = useState<string[]>(readClosed);
  const close = (ids: string[]) => {
    const next = [...new Set([...closed, ...ids])];
    setClosed(next);
    try {
      localStorage.setItem(TIPS_KEY, JSON.stringify(next));
    } catch {
      /* sem espaço: as dicas voltam na próxima abertura */
    }
  };
  const tips = pendingTips(closed);
  if (tips.length === 0) return null;
  return (
    <section className="mt-4 flex w-full max-w-xl flex-col gap-2" aria-label={t("Dicas")}>
      <div className="grid grid-cols-2 gap-2">
        {tips.map((x) => (
          <div key={x.id} className="relative flex gap-2.5 rounded-xl bg-surface p-3 text-left shadow-[0_1px_1px_rgb(0_0_0/0.05)]">
            <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-accent-soft text-accent">
              <Icon name={x.icon} size={16} />
            </span>
            <span className="min-w-0 pr-5">
              <span className="block text-sm font-medium">{x.title}</span>
              <span className="block text-xs text-muted">{x.text}</span>
            </span>
            <button type="button" aria-label={t("Fechar dica")} className="absolute right-1.5 top-1.5 flex h-6 w-6 items-center justify-center rounded-full text-muted hover:bg-surface-2" onClick={() => close([x.id])}>
              <Icon name="close" size={12} />
            </button>
          </div>
        ))}
      </div>
      <button type="button" className="self-center rounded-lg px-3 py-1 text-xs text-muted hover:bg-surface hover:text-text" onClick={() => close(allTips().map((x) => x.id))}>
        {t("Entendi, esconder as dicas")}
      </button>
    </section>
  );
}
