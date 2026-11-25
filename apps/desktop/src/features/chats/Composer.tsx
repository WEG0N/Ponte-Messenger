// Compositor (C01, B11, C14): Enter envia, Shift+Enter quebra a linha. O rascunho fica salvo por conversa; enquanto
// o usuário digita, a outra pessoa vê "digitando…". Sem conexão, a mensagem entra na fila e sai quando reconectar.
import { useEffect, useRef, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import { Icon } from "../../ui/Icon";

const MAX_CHARS = 65_536;
const TYPING_REPEAT_MS = 8_000;
const TYPING_IDLE_MS = 4_000;

export function Composer({ chat, onSent }: { chat: string; onSent?: () => void }) {
  const [text, setText] = useState("");
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const ref = useRef<HTMLTextAreaElement>(null);
  const lastTyping = useRef(0);
  const idleTimer = useRef<number | undefined>(undefined);
  const latest = useRef("");

  // Rascunho salvo.
  useEffect(() => {
    let alive = true;
    commands
      .getDraft(chat)
      .then((d) => {
        if (!alive) return;
        setText(d ?? "");
        latest.current = d ?? "";
        setLoaded(true);
        ref.current?.focus();
      })
      .catch((e: unknown) => setError(String(e)));
    return () => {
      alive = false;
      // Ao sair da conversa: grava o rascunho e avisa que parou de digitar.
      void commands.setDraft(chat, latest.current).catch(() => {});
      if (lastTyping.current) void commands.setActivity(chat, "idle").catch(() => {});
      window.clearTimeout(idleTimer.current);
    };
  }, [chat]);

  // Grava o rascunho com atraso enquanto digita.
  useEffect(() => {
    if (!loaded) return;
    const t = window.setTimeout(() => void commands.setDraft(chat, text).catch(() => {}), 600);
    return () => window.clearTimeout(t);
  }, [chat, text, loaded]);

  // Altura acompanha o texto, até ~8 linhas.
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 180)}px`;
  }, [text]);

  function typing() {
    const now = Date.now();
    if (now - lastTyping.current > TYPING_REPEAT_MS) {
      lastTyping.current = now;
      void commands.setActivity(chat, "typing").catch(() => {});
    }
    window.clearTimeout(idleTimer.current);
    idleTimer.current = window.setTimeout(() => {
      lastTyping.current = 0;
      void commands.setActivity(chat, "idle").catch(() => {});
    }, TYPING_IDLE_MS);
  }

  async function send() {
    const body = text.trimEnd();
    if (!body.trim() || sending) return;
    setSending(true);
    setError(null);
    try {
      await commands.sendText(chat, body);
      setText("");
      latest.current = "";
      window.clearTimeout(idleTimer.current);
      lastTyping.current = 0;
      void commands.setActivity(chat, "idle").catch(() => {});
      onSent?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setSending(false);
      ref.current?.focus();
    }
  }

  const tooLong = text.length > MAX_CHARS;
  return (
    <footer className="shrink-0 px-[6%] pb-4 pt-2">
      {error && (
        <p className="m-0 mb-1.5 text-xs text-danger" role="alert">
          {error}
        </p>
      )}
      <div className="flex items-end gap-2 rounded-[22px] border border-border bg-surface py-1.5 pl-4 pr-1.5 shadow-[0_1px_2px_rgb(0_0_0/0.05)] focus-within:border-accent/60">
        <textarea
          ref={ref}
          rows={1}
          value={text}
          disabled={!loaded}
          placeholder="Escreva uma mensagem"
          aria-label="Mensagem"
          className="max-h-[180px] min-h-[36px] flex-1 resize-none bg-transparent py-2 text-[14.5px] leading-5 text-text outline-none placeholder:text-muted"
          onChange={(e) => {
            setText(e.target.value);
            latest.current = e.target.value;
            if (e.target.value) typing();
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void send();
            }
          }}
        />
        <button
          type="button"
          aria-label="Enviar"
          title="Enviar (Enter)"
          className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-accent text-on-accent transition-colors hover:bg-accent-strong disabled:bg-surface-2 disabled:text-muted"
          disabled={!text.trim() || sending || tooLong}
          onClick={() => void send()}
        >
          <Icon name="send" size={18} />
        </button>
      </div>
      {tooLong && <p className="m-0 mt-1 text-xs text-danger">Mensagem longa demais (máximo de 65 536 caracteres).</p>}
    </footer>
  );
}
