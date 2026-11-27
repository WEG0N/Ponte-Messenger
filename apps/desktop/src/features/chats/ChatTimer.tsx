// Mensagens temporárias da conversa (C15): o temporizador atual (para o aviso no topo) e o seletor nos painéis do
// contato e do grupo.
import { useEffect, useState } from "react";
import { commands, events } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { TIMER_OPTIONS } from "../../lib/privacy";

/** Rótulo do temporizador ("24 horas", "7 dias"…), ou `null` se desligado. */
export function timerLabel(secs: number): string | null {
  if (!secs) return null;
  return TIMER_OPTIONS.find((o) => o.secs === secs)?.label ?? t("{0} s", { 0: secs });
}

/** Temporizador atual da conversa, atualizado quando algo muda. */
export function useChatTimer(chat: string): number {
  const [secs, setSecs] = useState(0);
  useEffect(() => {
    const load = () =>
      void commands
        .chatTimer(chat)
        .then(setSecs)
        .catch(() => {});
    load();
    const un = events.chatsChangedEvent.listen(() => load());
    return () => {
      void un.then((f) => f());
    };
  }, [chat]);
  return secs;
}

export function ChatTimerSetting({ chat, canEdit }: { chat: string; canEdit: boolean }) {
  const secs = useChatTimer(chat);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  return (
    <section className="flex flex-col gap-1 rounded-xl bg-surface-2 p-3 text-sm">
      <label className="flex items-center justify-between gap-3">
        <span>
          <span className="block font-medium">{t("Mensagens temporárias")}</span>
          <span className="text-xs text-muted">{t("As novas mensagens somem depois do prazo escolhido.")}</span>
        </span>
        <select
          className="rounded-lg border border-border bg-surface px-2 py-1 text-sm disabled:opacity-60"
          value={secs}
          disabled={busy || !canEdit}
          aria-label={t("Mensagens temporárias")}
          onChange={(e) => {
            setBusy(true);
            setError(null);
            void commands
              .setChatTimer(chat, Number(e.target.value))
              .catch((err: unknown) => setError(errorText(err)))
              .finally(() => setBusy(false));
          }}
        >
          {TIMER_OPTIONS.map((o) => (
            <option key={o.secs} value={o.secs}>
              {o.label}
            </option>
          ))}
        </select>
      </label>
      {!canEdit && <span className="text-xs text-muted">{t("Só admins podem mudar neste grupo.")}</span>}
      {error && <span className="text-xs text-danger">{error}</span>}
    </section>
  );
}
