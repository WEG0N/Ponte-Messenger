// Compositor (C01, B11, C14): Enter envia, Shift+Enter quebra a linha. O rascunho fica salvo por conversa; enquanto
// o usuário digita, a outra pessoa vê "digitando…". Sem conexão, a mensagem entra na fila e sai quando reconectar.
import { useEffect, useRef, useState } from "react";
import { commands } from "../../lib/ipc/bindings";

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
    <footer className="border-t border-border bg-surface px-3 py-2">
      {error && (
        <p className="m-0 mb-1 text-xs text-danger" role="alert">
          {error}
        </p>
      )}
      <div className="flex items-end gap-2">
        <textarea
          ref={ref}
          rows={1}
          value={text}
          disabled={!loaded}
          placeholder="Digite uma mensagem"
          aria-label="Mensagem"
          className="max-h-[180px] min-h-[38px] flex-1 resize-none rounded-card border border-border bg-bg px-3 py-2 text-sm leading-5"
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
          className="h-[38px] rounded-card bg-accent px-4 text-sm font-medium text-white disabled:opacity-50"
          disabled={!text.trim() || sending || tooLong}
          onClick={() => void send()}
        >
          Enviar
        </button>
      </div>
      {tooLong && <p className="m-0 mt-1 text-xs text-danger">Mensagem longa demais (máximo de 65 536 caracteres).</p>}
    </footer>
  );
}
