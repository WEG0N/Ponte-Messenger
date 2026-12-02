// Sugestões de "@" (C10) para qualquer campo de texto de um grupo: participantes carregados no primeiro "@",
// setas para escolher, Enter/Tab para inserir, Esc para fechar.
import { useEffect, useState, type ReactNode } from "react";
import { commands, type MemberView } from "../../lib/ipc/bindings";
import { ALL_TOKEN, insertMention, matchCandidates, matchesAll, mentionQuery } from "../../lib/mentions";
import { t } from "../../lib/i18n";
import { Avatar } from "./Avatar";

export function useMentionPicker(
  chat: string,
  enabled: boolean,
  text: string,
  apply: (text: string, caret: number) => void,
) {
  const [candidates, setCandidates] = useState<MemberView[] | null>(null);
  const [caret, setCaret] = useState(0);
  const [pick, setPick] = useState(0);
  const [closed, setClosed] = useState(false);
  const mq = enabled && !closed ? mentionQuery(text, caret) : null;
  // "Todos" no topo (menção a todos do grupo), quando o termo combina.
  const everyone: MemberView = { jid: ALL_TOKEN, name: t("Todos"), phone: null, role: "member", me: false };
  const suggestions =
    mq && candidates ? [...(matchesAll(mq.query) ? [everyone] : []), ...matchCandidates(candidates, mq.query)] : [];
  useEffect(() => {
    if (mq && candidates == null) {
      void commands
        .mentionCandidates(chat)
        .then((c) => setCandidates(c as MemberView[]))
        .catch(() => setCandidates([]));
    }
  }, [mq, candidates, chat]);

  function choose(m: MemberView) {
    if (!mq) return;
    const r = insertMention(text, mq.start, caret, m);
    setCaret(r.caret);
    setPick(0);
    apply(r.text, r.caret);
  }

  /** Depois de cada mudança no texto ou no cursor. */
  function moved(at: number, typed = false) {
    setCaret(at);
    if (typed) {
      setClosed(false);
      setPick(0);
    }
  }

  /** Teclas da lista aberta; `true` se a tecla foi usada aqui. */
  function keyDown(e: React.KeyboardEvent): boolean {
    if (suggestions.length === 0) return false;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const d = e.key === "ArrowDown" ? 1 : -1;
      setPick((p) => (p + d + suggestions.length) % suggestions.length);
      return true;
    }
    if (e.key === "Enter" || e.key === "Tab") {
      e.preventDefault();
      choose(suggestions[Math.min(pick, suggestions.length - 1)]!);
      return true;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      setClosed(true);
      return true;
    }
    return false;
  }

  const list: ReactNode =
    suggestions.length > 0 ? (
      <ul role="listbox" aria-label={t("Mencionar participante")} className="absolute bottom-full left-0 z-30 mb-2 max-h-72 w-72 list-none overflow-y-auto rounded-xl border border-border bg-surface p-1 shadow-xl">
        {suggestions.map((m, i) => (
          <li key={m.jid}>
            <button
              type="button"
              role="option"
              aria-selected={i === pick}
              className={`flex w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left text-sm ${i === pick ? "bg-surface-2" : "hover:bg-surface-2"}`}
              onMouseDown={(e) => {
                e.preventDefault();
                choose(m);
              }}
            >
              <Avatar id={m.jid} name={m.name} size={30} group={m.jid === ALL_TOKEN} />
              <span className="min-w-0 flex-1 truncate">{m.name}</span>
              {m.jid === ALL_TOKEN && <span className="shrink-0 text-xs text-muted">{t("todos do grupo")}</span>}
              {m.phone && m.phone !== m.name && <span className="shrink-0 text-xs text-muted">{m.phone}</span>}
            </button>
          </li>
        ))}
      </ul>
    ) : null;

  return { open: suggestions.length > 0, list, keyDown, moved };
}
