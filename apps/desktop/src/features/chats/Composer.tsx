// Compositor (C01, B11, C14): Enter envia, Shift+Enter quebra a linha. O rascunho fica salvo por conversa; enquanto
// o usuário digita, a outra pessoa vê "digitando…". Sem conexão, a mensagem entra na fila e sai quando reconectar.
import { useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { commands, type MessageView, type PreparedMedia } from "../../lib/ipc/bindings";
import { AttachmentDialog } from "./AttachmentDialog";
import { plainText } from "../../lib/formatting";
import { Icon } from "../../ui/Icon";

const MAX_CHARS = 65_536;
const TYPING_REPEAT_MS = 8_000;
const TYPING_IDLE_MS = 4_000;

export function Composer({
  chat,
  replyTo = null,
  editing = null,
  onCancel,
  onSent,
}: {
  chat: string;
  /** Respondendo a esta mensagem (C03). */
  replyTo?: MessageView | null;
  /** Editando esta mensagem (C06): o texto dela vai para o campo, e enviar troca o texto. */
  editing?: MessageView | null;
  onCancel?: () => void;
  onSent?: () => void;
}) {
  const [text, setText] = useState("");
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const ref = useRef<HTMLTextAreaElement>(null);
  const lastTyping = useRef(0);
  const idleTimer = useRef<number | undefined>(undefined);
  const latest = useRef("");
  const [attachments, setAttachments] = useState<PreparedMedia[] | null>(null);
  const [preparing, setPreparing] = useState(false);

  async function attach(paths: string[]) {
    if (paths.length === 0) return;
    setPreparing(true);
    setError(null);
    try {
      const prepared: PreparedMedia[] = [];
      for (const p of paths.slice(0, 30)) prepared.push(await commands.prepareMedia(p));
      setAttachments(prepared);
    } catch (e) {
      setError(String(e));
    } finally {
      setPreparing(false);
    }
  }

  // Arrastar e soltar arquivos do Explorador na conversa.
  useEffect(() => {
    const un = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === "drop" && !editing) void attach(e.payload.paths);
    });
    return () => {
      void un.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chat, editing]);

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

  // Editar: o texto atual vai para o campo; cancelar volta o rascunho.
  const draftBeforeEdit = useRef<string | null>(null);
  useEffect(() => {
    if (editing) {
      if (draftBeforeEdit.current == null) draftBeforeEdit.current = latest.current;
      setText(editing.body ?? "");
    } else if (draftBeforeEdit.current != null) {
      setText(draftBeforeEdit.current);
      latest.current = draftBeforeEdit.current;
      draftBeforeEdit.current = null;
    }
    ref.current?.focus();
  }, [editing]);
  useEffect(() => {
    if (replyTo) ref.current?.focus();
  }, [replyTo]);

  // Grava o rascunho com atraso enquanto digita (não durante uma edição).
  useEffect(() => {
    if (!loaded || editing) return;
    const t = window.setTimeout(() => void commands.setDraft(chat, text).catch(() => {}), 600);
    return () => window.clearTimeout(t);
  }, [chat, text, loaded, editing]);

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
      if (editing) {
        await commands.messageAction(chat, editing.id, { kind: "edit", text: body });
        draftBeforeEdit.current = null;
        setText(latest.current);
        onSent?.();
        return;
      }
      await commands.sendText(chat, body, replyTo?.id ?? null);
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
      {(replyTo || editing) && (
        <div className="mb-1.5 flex items-center gap-3 rounded-xl border border-border bg-surface px-3 py-2">
          <span className="text-accent">
            <Icon name={editing ? "edit" : "reply"} size={18} />
          </span>
          <div className="min-w-0 flex-1 border-l-4 border-accent pl-2 text-[13px]">
            <div className="font-semibold text-accent">
              {editing ? "Editando mensagem" : replyTo!.from_me ? "Respondendo a você" : `Respondendo a ${replyTo!.sender_name ?? "esta mensagem"}`}
            </div>
            <div className="truncate text-muted">{plainText((editing ?? replyTo)!.body ?? (editing ?? replyTo)!.placeholder ?? "Mensagem")}</div>
          </div>
          <button type="button" aria-label="Cancelar" title="Cancelar (Esc)" className="flex h-7 w-7 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text" onClick={onCancel}>
            <Icon name="close" size={16} />
          </button>
        </div>
      )}
      {attachments && (
        <AttachmentDialog
          chat={chat}
          items={attachments}
          replyTo={replyTo}
          onClose={() => setAttachments(null)}
          onSent={() => onSent?.()}
        />
      )}
      <div className="flex items-end gap-2 rounded-[22px] border border-border bg-surface py-1.5 pl-4 pr-1.5 shadow-[0_1px_2px_rgb(0_0_0/0.05)] focus-within:border-accent/60">
        {!editing && (
          <button
            type="button"
            aria-label="Anexar arquivos"
            title="Anexar arquivos (ou arraste para a conversa)"
            className="-ml-2 flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text disabled:opacity-50"
            disabled={preparing}
            onClick={() =>
              void commands
                .pickFiles()
                .then((p) => attach(p))
                .catch((e: unknown) => setError(String(e)))
            }
          >
            {preparing ? <span className="h-4 w-4 animate-spin rounded-full border-2 border-current border-t-transparent" /> : <Icon name="attach" size={20} />}
          </button>
        )}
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
            if (!editing) latest.current = e.target.value;
            if (e.target.value && !editing) typing();
          }}
          onKeyDown={(e) => {
            if (e.key === "Escape" && (replyTo || editing)) {
              e.preventDefault();
              onCancel?.();
            }
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void send();
            }
          }}
        />
        <button
          type="button"
          aria-label={editing ? "Salvar edição" : "Enviar"}
          title={editing ? "Salvar edição (Enter)" : "Enviar (Enter)"}
          className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-accent text-on-accent transition-colors hover:bg-accent-strong disabled:bg-surface-2 disabled:text-muted"
          disabled={!text.trim() || sending || tooLong}
          onClick={() => void send()}
        >
          <Icon name={editing ? "check" : "send"} size={18} />
        </button>
      </div>
      {tooLong && <p className="m-0 mt-1 text-xs text-danger">Mensagem longa demais (máximo de 65 536 caracteres).</p>}
    </footer>
  );
}
