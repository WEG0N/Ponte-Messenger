// Texto de mensagem com a formatação do WhatsApp (C02), renderizado sem HTML cru.
import { Fragment, type ReactNode } from "react";
import { parseMessage, type Inline } from "../../lib/formatting";

function inline(nodes: Inline[]): ReactNode {
  return nodes.map((n, k) => {
    switch (n.t) {
      case "text":
        return <Fragment key={k}>{n.v}</Fragment>;
      case "code":
        return (
          <code key={k} className="rounded bg-black/10 px-1 font-mono text-[0.92em]">
            {n.v}
          </code>
        );
      case "b":
        return <strong key={k}>{inline(n.c)}</strong>;
      case "i":
        return <em key={k}>{inline(n.c)}</em>;
      case "s":
        return <s key={k}>{inline(n.c)}</s>;
    }
  });
}

export function RichText({ text }: { text: string }) {
  return (
    <>
      {parseMessage(text).map((b, k) => {
        switch (b.t) {
          case "p":
            return (
              <span key={k} className="block whitespace-pre-wrap break-words">
                {inline(b.c)}
              </span>
            );
          case "quote":
            return (
              <span key={k} className="block whitespace-pre-wrap break-words border-l-4 border-current/40 pl-2 opacity-90">
                {inline(b.c)}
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
                  <li key={j}>{inline(it)}</li>
                ))}
              </ul>
            );
          case "ol":
            return (
              <ol key={k} start={b.start} className="m-0 list-decimal pl-5">
                {b.items.map((it, j) => (
                  <li key={j}>{inline(it)}</li>
                ))}
              </ol>
            );
        }
      })}
    </>
  );
}
