// Exceção do Não perturbe (M08): esta conversa avisa mesmo com o Não perturbe ligado (à mão ou no horário).
import { useEffect, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";

export function DndException({ jid, className = "" }: { jid: string; className?: string }) {
  const [on, setOn] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    setOn(null);
    void commands
      .dndException(jid)
      .then((v) => alive && setOn(v))
      .catch(() => alive && setOn(false));
    return () => {
      alive = false;
    };
  }, [jid]);
  return (
    <label className={`flex cursor-pointer items-center justify-between gap-3 text-sm ${className}`}>
      <span>
        <span className="block">{t("Avisar mesmo no Não perturbe")}</span>
        <span className="text-xs text-muted">{error ?? t("Mensagens e chamadas desta conversa sempre avisam.")}</span>
      </span>
      <input
        type="checkbox"
        checked={on ?? false}
        disabled={on == null}
        onChange={(e) => {
          const v = e.target.checked;
          setOn(v);
          setError(null);
          void commands.setDndException(jid, v).catch((err: unknown) => {
            setOn(!v);
            setError(errorText(err));
          });
        }}
      />
    </label>
  );
}
