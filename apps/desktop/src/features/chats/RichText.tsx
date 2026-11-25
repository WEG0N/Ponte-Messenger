// Texto de mensagem com a formatação do WhatsApp (C02), renderizado sem HTML cru.
import { Fragment, type ReactNode } from "react";
import { parseMessage, type Inline } from "../../lib/formatting";
import { splitMentions } from "../../lib/mentions";
import type { MentionView } from "../../lib/ipc/bindings";

/** "@5511…" citado (C10) vira "@Nome" destacado; a menção a esta conta tem destaque mais forte. */
function withMentions(v: string, mentions: MentionView[]): ReactNode {
  if (mentions.length === 0) return v;
  return splitMentions(v, mentions).map((p, k) =>
    typeof p === "string" ? (
      <Fragment key={k}>{p}</Fragment>
    ) : (
      <span key={k} className={`font-medium text-accent ${p.me ? "rounded bg-accent-soft px-0.5" : ""}`}>
        @{p.name}
      </span>
    ),
  );
}

function inline(nodes: Inline[], mentions: MentionView[]): ReactNode {
  return nodes.map((n, k) => {
    switch (n.t) {
      case "text":
        return <Fragment key={k}>{withMentions(n.v, mentions)}</Fragment>;
      case "code":
        return (
          <code key={k} className="rounded bg-black/10 px-1 font-mono text-[0.92em]">
            {n.v}
          </code>
        );
      case "b":
        return <strong key={k}>{inline(n.c, mentions)}</strong>;
      case "i":
        return <em key={k}>{inline(n.c, mentions)}</em>;
      case "s":
        return <s key={k}>{inline(n.c, mentions)}</s>;
    }
  });
}

export function RichText({ text, mentions = [] }: { text: string; mentions?: MentionView[] }) {
  return (
    <>
      {parseMessage(text).map((b, k) => {
        switch (b.t) {
          case "p":
            return (
              <span key={k} className="block whitespace-pre-wrap break-words">
                {inline(b.c, mentions)}
              </span>
            );
          case "quote":
            return (
              <span key={k} className="block whitespace-pre-wrap break-words border-l-4 border-current/40 pl-2 opacity-90">
                {inline(b.c, mentions)}
              </span>
            );
          case "pre":
            return (
              <pre key={k} className="m-0 whitespace-pre-wrap break-words font-mono text-[0.92em]">
                {b.v}
              </pre>
            );
          case "ul":
            return (
              <ul key={k} className="m-0 list-disc pl-5">
                {b.items.map((it, j) => (
                  <li key={j}>{inline(it, mentions)}</li>
                ))}
              </ul>
            );
          case "ol":
            return (
              <ol key={k} start={b.start} className="m-0 list-decimal pl-5">
                {b.items.map((it, j) => (
                  <li key={j}>{inline(it, mentions)}</li>
                ))}
              </ol>
            );
        }
      })}
    </>
  );
}
