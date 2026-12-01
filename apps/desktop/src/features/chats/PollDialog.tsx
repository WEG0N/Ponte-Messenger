// Criar enquete (C17): pergunta, até 12 opções (um campo novo aparece ao preencher o último) e se cada pessoa pode
// marcar mais de uma.
import { useEffect, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { filledOptions, pollProblem, withSpareField } from "../../lib/polls";
import { Icon } from "../../ui/Icon";

/** `submit`: envia de outro jeito (enquete em canal, H05); sem ele, vai para a conversa `chat`. */
export function PollDialog({
  chat,
  onClose,
  onSent,
  submit,
}: {
  chat: string;
  onClose: () => void;
  onSent: () => void;
  submit?: (question: string, options: string[], multiple: boolean) => Promise<unknown>;
}) {
  const [question, setQuestion] = useState("");
  const [options, setOptions] = useState<string[]>(["", ""]);
  const [multiple, setMultiple] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [touched, setTouched] = useState(false);
  const problem = pollProblem(question, options);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, onClose]);

  function send() {
    setTouched(true);
    if (problem) return;
    setBusy(true);
    setError(null);
    void (submit ? submit(question.trim(), filledOptions(options), multiple) : commands.sendPoll(chat, question.trim(), filledOptions(options), multiple))
      .then(onSent)
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  }

  return (
    <div role="dialog" aria-label={t("Criar enquete")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex max-h-full w-full max-w-md flex-col gap-4 rounded-2xl bg-surface p-5 shadow-2xl">
        <div className="flex items-center gap-2">
          <button type="button" aria-label={t("Fechar")} className="rounded-full p-1 hover:bg-surface-2" onClick={onClose} disabled={busy}>
            <Icon name="close" size={18} />
          </button>
          <h2 className="m-0 text-base font-semibold">{t("Criar enquete")}</h2>
        </div>
        <label className="flex flex-col gap-1 text-sm">
          <span className="text-xs text-muted">{t("Pergunta")}</span>
          <input
            autoFocus
            value={question}
            maxLength={255}
            placeholder={t("Faça uma pergunta")}
            className="rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent"
            onChange={(e) => setQuestion(e.target.value)}
          />
        </label>
        <div className="flex min-h-0 flex-col gap-1 overflow-y-auto">
          <span className="text-xs text-muted">{t("Opções")}</span>
          {options.map((o, i) => (
            <input
              key={i}
              value={o}
              maxLength={100}
              aria-label={t("Opção {0}", { 0: i + 1 })}
              placeholder={t("Adicionar opção")}
              className="rounded-lg border border-border bg-surface-2 px-3 py-2 text-sm outline-none focus:border-accent"
              onChange={(e) => setOptions((old) => withSpareField(old.map((x, j) => (j === i ? e.target.value : x))))}
              onKeyDown={(e) => e.key === "Enter" && send()}
            />
          ))}
        </div>
        <label className="flex items-center gap-2 text-sm">
          <input type="checkbox" checked={multiple} onChange={(e) => setMultiple(e.target.checked)} />
          {t("Permitir várias respostas")}
        </label>
        {((touched && problem) || error) && <p className="m-0 text-xs text-danger">{error ?? problem}</p>}
        <div className="flex justify-end gap-2">
          <button type="button" className="rounded-lg px-3 py-1.5 text-sm hover:bg-surface-2" onClick={onClose} disabled={busy}>
            {t("Cancelar")}
          </button>
          <button
            type="button"
            className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-white disabled:opacity-50"
            disabled={busy || (touched && problem !== null)}
            onClick={send}
          >
            <Icon name="send" size={16} /> {t("Enviar")}
          </button>
        </div>
      </div>
    </div>
  );
}
