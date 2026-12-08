// Botões embaixo do texto (0.1.14): copiar Pix, boleto, CPF, CNPJ ou CEP já no formato certo, e levar uma data com
// horário para a agenda do Windows. Só aparece quando a mensagem tem algo assim.
import { useMemo, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { findCopyables, type CopyKind } from "../../lib/smartCopy";
import { findDate, icsStamp } from "../../lib/dateDetect";
import { Icon } from "../../ui/Icon";

const LABELS: Record<CopyKind, () => string> = {
  pix_code: () => t("Copiar Pix copia e cola"),
  pix_key: () => t("Copiar chave Pix"),
  boleto: () => t("Copiar código do boleto"),
  cpf: () => t("Copiar CPF"),
  cnpj: () => t("Copiar CNPJ"),
  cep: () => t("Copiar CEP"),
};

export function SmartActions({ text, at, onError }: { text: string; at: number | null; onError: (e: string) => void }) {
  const copyables = useMemo(() => findCopyables(text), [text]);
  const date = useMemo(() => findDate(text, new Date(at ?? Date.now())), [text, at]);
  const [copied, setCopied] = useState<string | null>(null);
  if (copyables.length === 0 && !date) return null;

  const copy = (v: string) =>
    void navigator.clipboard
      .writeText(v)
      .then(() => {
        setCopied(v);
        window.setTimeout(() => setCopied((c) => (c === v ? null : c)), 1500);
      })
      .catch((e: unknown) => onError(errorText(e)));

  const toCalendar = () => {
    if (!date) return;
    const end = new Date(date.start.getTime() + 60 * 60_000);
    const title = text.split("\n").find((l) => l.trim())?.trim().slice(0, 80) ?? t("Compromisso");
    void commands.addToCalendar(title, text, icsStamp(date.start), icsStamp(end)).catch((e: unknown) => onError(errorText(e)));
  };

  const chip = "inline-flex max-w-full items-center gap-1.5 rounded-full border border-current/20 px-2.5 py-1 text-[12px] hover:bg-black/5 dark:hover:bg-white/10";
  return (
    <div className="mt-1.5 flex flex-wrap gap-1.5">
      {copyables.map((c) => (
        <button key={c.value} type="button" className={chip} title={c.value} onClick={() => copy(c.value)}>
          <Icon name={copied === c.value ? "check" : "copy"} size={14} />
          <span className="truncate">{copied === c.value ? t("Copiado") : LABELS[c.kind]()}</span>
        </button>
      ))}
      {date && (
        <button type="button" className={chip} title={t("Abre no calendário do Windows para você conferir e salvar")} onClick={toCalendar}>
          <Icon name="calendar" size={14} />
          <span className="truncate">
            {t("Adicionar à agenda")} ·{" "}
            {date.start.toLocaleString(undefined, { weekday: "short", day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" })}
          </span>
        </button>
      )}
    </div>
  );
}
