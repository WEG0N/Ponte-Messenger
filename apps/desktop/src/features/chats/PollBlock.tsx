// Bolha de enquete (C17): pergunta, opções com barra e contagem, e quem votou. Clicar numa opção vota (ou muda o
// voto); o resultado se atualiza quando chegam votos.
import { useEffect, useState } from "react";
import { commands, events, type PollInfo } from "../../lib/ipc/bindings";
import { errorText, plural, t } from "../../lib/i18n";
import { share, toggleChoice } from "../../lib/polls";
import { Icon } from "../../ui/Icon";

export function PollBlock({ chat, id, fallback, onError }: { chat: string; id: string; fallback: string | null; onError: (e: string) => void }) {
  const [poll, setPoll] = useState<PollInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [details, setDetails] = useState(false);
  useEffect(() => {
    const load = () =>
      void commands
        .pollView(chat, id)
        .then(setPoll)
        .catch(() => {});
    load();
    const un = events.chatsChangedEvent.listen(() => load());
    return () => {
      void un.then((f) => f());
    };
  }, [chat, id]);

  if (!poll) {
    return (
      <div className="flex items-center gap-1.5">
        <Icon name="info" size={15} />
        <span>{fallback ?? t("Enquete")}</span>
      </div>
    );
  }
  const mine = poll.options.filter((o) => o.mine).map((o) => o.name);
  const vote = (name: string) => {
    setBusy(true);
    void commands
      .votePoll(chat, id, toggleChoice(mine, name, poll.multiple))
      .catch((e: unknown) => onError(errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="flex min-w-[240px] flex-col gap-2">
      <div className="font-semibold">{poll.question}</div>
      <div className="text-xs opacity-75">{poll.multiple ? t("Selecione uma ou mais opções") : t("Selecione uma opção")}</div>
      <div className="flex flex-col gap-1.5" role={poll.multiple ? "group" : "radiogroup"} aria-label={poll.question}>
        {poll.options.map((o) => (
          <button
            key={o.name}
            type="button"
            role={poll.multiple ? "checkbox" : "radio"}
            aria-checked={o.mine}
            disabled={busy}
            className="flex flex-col gap-1 rounded-lg px-1 py-1 text-left hover:bg-black/5 disabled:opacity-60"
            onClick={() => vote(o.name)}
          >
            <span className="flex items-center gap-2">
              <span className={`flex h-4 w-4 shrink-0 items-center justify-center border-2 border-current ${poll.multiple ? "rounded" : "rounded-full"} ${o.mine ? "bg-accent text-white" : "opacity-60"}`}>
                {o.mine && <Icon name="check" size={11} />}
              </span>
              <span className="min-w-0 flex-1 break-words">{o.name}</span>
              <span className="shrink-0 text-xs opacity-75">{o.voters.length}</span>
            </span>
            <span className="ml-6 h-1.5 overflow-hidden rounded-full bg-black/10">
              <span className="block h-full rounded-full bg-accent" style={{ width: `${share(o.voters.length, poll.voters)}%` }} />
            </span>
          </button>
        ))}
      </div>
      <button type="button" className="self-center text-xs font-medium text-accent hover:underline disabled:no-underline disabled:opacity-60" disabled={poll.voters === 0} onClick={() => setDetails((d) => !d)}>
        {poll.voters === 0 ? t("Nenhum voto ainda") : details ? t("Ocultar votos") : plural(poll.voters, "Ver votos ({n} pessoa)", "Ver votos ({n} pessoas)")}
      </button>
      {details && (
        <div className="flex flex-col gap-1.5 rounded-lg bg-black/5 p-2 text-xs">
          {poll.options
            .filter((o) => o.voters.length > 0)
            .map((o) => (
              <div key={o.name}>
                <div className="font-semibold">{o.name}</div>
                <div className="opacity-80">{o.voters.map((v) => (v.jid === "me" ? t("Você") : v.name)).join(", ")}</div>
              </div>
            ))}
        </div>
      )}
    </div>
  );
}
