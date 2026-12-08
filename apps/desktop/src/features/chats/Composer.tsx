// Compositor (C01, B11, C14): Enter envia, Shift+Enter quebra a linha. O rascunho fica salvo por conversa; enquanto
// o usuário digita, a outra pessoa vê "digitando…". Sem conexão, a mensagem entra na fila e sai quando reconectar.
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { ScheduleDialog } from "./ScheduleDialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { commands, type LinkCard, type MemberView, type MessageView, type PreparedMedia, type QuickReplyView } from "../../lib/ipc/bindings";
import { matchQuickReplies, quickQuery } from "../../lib/quickReplies";
import { firstLink } from "../../lib/gallery";
import { ALL_TOKEN, insertMention, matchCandidates, matchesAll, mentionQuery } from "../../lib/mentions";
import { Avatar } from "./Avatar";
import { AttachmentDialog } from "./AttachmentDialog";
import { EventDialog } from "./EventBlock";
import { takeSharedFor } from "./ShareDialog";
import { replaceEmojiShortcut } from "../../lib/emojiReplace";
import { recordedMs, togglePauseClock, VoiceCapture, type RecordingClock } from "../../lib/voiceCapture";
import { formatClock } from "../../lib/format";
import { plainText } from "../../lib/formatting";
import { Icon } from "../../ui/Icon";
import { sendsOnKey, usePreferences } from "../../lib/prefs";
import { insertAt, rememberEmoji } from "../../lib/emojis";
import { currentLang, errorText, t } from "../../lib/i18n";
import { isLongPaste, pasteFileName } from "../../lib/unread";

// Janelas abertas sob demanda: ficam fora do carregamento inicial.
const PollDialog = lazy(() => import("./PollDialog").then((m) => ({ default: m.PollDialog })));
const ContactPickerDialog = lazy(() => import("./ContactPickerDialog").then((m) => ({ default: m.ContactPickerDialog })));
const StickerMaker = lazy(() => import("./StickerMaker").then((m) => ({ default: m.StickerMaker })));
const CameraDialog = lazy(() => import("./CameraDialog").then((m) => ({ default: m.CameraDialog })));
const EmojiPicker = lazy(() => import("./EmojiPicker").then((m) => ({ default: m.EmojiPicker })));

const MAX_CHARS = 65_536;
const TYPING_REPEAT_MS = 8_000;
const TYPING_IDLE_MS = 4_000;

export function Composer({
  chat,
  replyTo = null,
  replyChat = null,
  editing = null,
  onCancel,
  onSent,
  group = false,
}: {
  chat: string;
  /** Conversa de grupo: "@" sugere participantes (C10). */
  group?: boolean;
  /** Respondendo a esta mensagem (C03). */
  replyTo?: MessageView | null;
  /** Resposta em particular (C04): o grupo de onde vem `replyTo`. */
  replyChat?: string | null;
  /** Editando esta mensagem (C06): o texto dela vai para o campo, e enviar troca o texto. */
  editing?: MessageView | null;
  onCancel?: () => void;
  onSent?: () => void;
}) {
  const [text, setText] = useState("");
  // Prévia de link (C19): busca a do primeiro link digitado (o núcleo não busca com as prévias desativadas, K08);
  // o "×" manda sem ela.
  const [preview, setPreview] = useState<LinkCard | null>(null);
  const [dismissedLink, setDismissedLink] = useState<string | null>(null);
  const typedLink = editing ? null : firstLink(text);
  const wantedLink = typedLink && text.includes(typedLink) && typedLink !== dismissedLink ? typedLink : null;
  useEffect(() => {
    if (!wantedLink) {
      setPreview(null);
      return;
    }
    let alive = true;
    const h = window.setTimeout(() => {
      void commands
        .linkPreview(wantedLink)
        .then((p) => alive && setPreview(p))
        .catch(() => alive && setPreview(null));
    }, 700);
    return () => {
      alive = false;
      window.clearTimeout(h);
    };
  }, [wantedLink]);
  const [prefs] = usePreferences();
  // Menções (C10): participantes carregados no primeiro "@", sugestão aberta e item destacado.
  const [candidates, setCandidates] = useState<MemberView[] | null>(null);
  const [caret, setCaret] = useState(0);
  const [emojiOpen, setEmojiOpen] = useState(false);
  // Caixa estreita: câmera, enquete, evento e contato vão para o menu "Mais opções".
  const [more, setMore] = useState(false);
  const [pick, setPick] = useState(0);
  const [mentionClosed, setMentionClosed] = useState(false);
  const mq = group && !mentionClosed ? mentionQuery(text, caret) : null;
  // "Todos" no topo (menção a todos do grupo), quando o termo combina.
  const everyone: MemberView = { jid: ALL_TOKEN, name: t("Todos"), phone: null, role: "member", me: false };
  const suggestions =
    mq && candidates ? [...(matchesAll(mq.query) ? [everyone] : []), ...matchCandidates(candidates, mq.query)] : [];
  // Respostas rápidas (C32, conta comercial): "/atalho" no começo da mensagem sugere o texto salvo.
  const [quick, setQuick] = useState<QuickReplyView[] | null>(null);
  const [quickClosed, setQuickClosed] = useState(false);
  const [quickPick, setQuickPick] = useState(0);
  const qq = !editing && !quickClosed && suggestions.length === 0 ? quickQuery(text) : null;
  const quickHits = qq != null && quick ? matchQuickReplies(quick, qq) : [];
  useEffect(() => {
    if (qq != null && quick == null) {
      void commands
        .quickReplies()
        .then((r) => setQuick(r.items))
        .catch(() => setQuick([]));
    }
  }, [qq, quick]);
  useEffect(() => {
    if (mq && candidates == null) {
      void commands
        .mentionCandidates(chat)
        .then((c) => setCandidates(c as MemberView[]))
        .catch(() => setCandidates([]));
    }
  }, [mq, candidates, chat]);
  function chooseQuick(q: QuickReplyView) {
    setText(q.message);
    latest.current = q.message;
    setQuickPick(0);
    setQuickClosed(true);
    const at = q.message.length;
    setCaret(at);
    requestAnimationFrame(() => {
      ref.current?.focus();
      ref.current?.setSelectionRange(at, at);
    });
  }
  function chooseMention(m: MemberView) {
    if (!mq) return;
    const r = insertMention(text, mq.start, caret, m);
    setText(r.text);
    latest.current = r.text;
    setCaret(r.caret);
    setPick(0);
    requestAnimationFrame(() => {
      ref.current?.focus();
      ref.current?.setSelectionRange(r.caret, r.caret);
    });
  }
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const ref = useRef<HTMLTextAreaElement>(null);
  const lastTyping = useRef(0);
  const idleTimer = useRef<number | undefined>(undefined);
  const latest = useRef("");
  // Texto grande colado (rodada 0.1.12): o que foi colado e o que havia antes, para voltar se virar .txt.
  const [bigPaste, setBigPaste] = useState<{ text: string; before: string } | null>(null);
  useEffect(() => {
    if (!text) setBigPaste(null);
  }, [text]);
  const pasteAsFile = () => {
    if (!bigPaste) return;
    const { text: pasted, before } = bigPaste;
    setBigPaste(null);
    setText(before);
    latest.current = before;
    setPreparing(true);
    void commands
      .prepareMediaBytes(pasteFileName(pasted), Array.from(new TextEncoder().encode(pasted)))
      .then((p) => setAttachments([p]))
      .catch((err: unknown) => setError(errorText(err)))
      .finally(() => setPreparing(false));
  };
  const [attachments, setAttachments] = useState<PreparedMedia[] | null>(null);
  const [pollOpen, setPollOpen] = useState(false);
  const [stickerMaker, setStickerMaker] = useState(false);
  const [camera, setCamera] = useState(false);
  const [eventOpen, setEventOpen] = useState(false);
  const [contactOpen, setContactOpen] = useState(false);
  const [scheduleOpen, setScheduleOpen] = useState(false);
  // Mensagem de voz (D06).
  const capture = useRef<VoiceCapture | null>(null);
  const [recording, setRecording] = useState<RecordingClock | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [now, setNow] = useState(0);
  const [level, setLevel] = useState(0);

  useEffect(() => {
    if (!recording) return;
    const t = window.setInterval(() => {
      setNow(Date.now());
      setLevel(capture.current?.level ?? 0);
    }, 100);
    return () => window.clearInterval(t);
  }, [recording]);

  // Saiu da conversa no meio de uma gravação: descarta.
  useEffect(
    () => () => {
      if (capture.current) {
        void capture.current.stop().catch(() => {});
        void commands.voiceCancel().catch(() => {});
        capture.current = null;
      }
    },
    [chat],
  );

  async function startVoice() {
    setError(null);
    const c = new VoiceCapture();
    try {
      await c.start();
      capture.current = c;
      setRecording({ since: Date.now(), pausedAt: null, pausedTotal: 0 });
      setPreviewing(false);
      setNow(Date.now());
    } catch (e) {
      await c.stop().catch(() => {});
      void commands.voiceCancel().catch(() => {});
      setError(String(e).includes("Permission") || String(e).includes("NotAllowed") ? t("Sem acesso ao microfone. Permita o uso do microfone para gravar.") : errorText(e));
    }
  }

  /** Pausar ou retomar a gravação; pausada, dá para ouvir o que já foi gravado. */
  function togglePause() {
    const c = capture.current;
    if (!c || !recording) return;
    if (recording.pausedAt == null) c.pause();
    else c.resume();
    setPreviewing(false);
    setRecording(togglePauseClock(recording, Date.now()));
  }

  function togglePreview() {
    const c = capture.current;
    if (!c) return;
    if (previewing) {
      c.stopPreview();
      setPreviewing(false);
    } else {
      setPreviewing(true);
      c.preview(() => setPreviewing(false));
    }
  }

  async function finishVoice(send: boolean) {
    const c = capture.current;
    capture.current = null;
    setRecording(null);
    setPreviewing(false);
    if (!c) return;
    try {
      await c.stop();
      if (send) {
        await commands.voiceSend(chat, replyTo?.id ?? null, replyChat);
        onSent?.();
      } else {
        await commands.voiceCancel();
      }
    } catch (e) {
      setError(errorText(e));
      void commands.voiceCancel().catch(() => {});
    }
  }
  const [preparing, setPreparing] = useState(false);
  // Arquivos vindos do "Enviar para" do Windows (M06) para esta conversa: direto para a prévia de envio.
  useEffect(() => {
    const p = takeSharedFor(chat);
    if (p.length > 0) void attach(p);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chat]);

  async function attach(paths: string[]) {
    if (paths.length === 0) return;
    setPreparing(true);
    setError(null);
    try {
      const prepared: PreparedMedia[] = [];
      for (const p of paths.slice(0, 30)) prepared.push(await commands.prepareMedia(p));
      setAttachments(prepared);
    } catch (e) {
      setError(errorText(e));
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
      .catch((e: unknown) => setError(errorText(e)));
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
      await commands.sendText(chat, body, replyTo?.id ?? null, replyChat, preview && body.includes(preview.url) ? preview : null);
      setPreview(null);
      setDismissedLink(null);
      setText("");
      latest.current = "";
      window.clearTimeout(idleTimer.current);
      lastTyping.current = 0;
      void commands.setActivity(chat, "idle").catch(() => {});
      onSent?.();
    } catch (e) {
      setError(errorText(e));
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
      {preview && wantedLink === preview.url && (
        <div className="mb-1.5 flex items-center gap-3 rounded-xl border border-border bg-surface px-3 py-2">
          <Icon name="attach" size={18} className="shrink-0 text-accent" />
          <div className="min-w-0 flex-1 text-[13px]">
            <div className="truncate font-semibold">{preview.title}</div>
            {preview.description && <div className="line-clamp-2 text-muted">{preview.description}</div>}
          </div>
          <button
            type="button"
            aria-label={t("Enviar sem a prévia do link")}
            title={t("Enviar sem a prévia do link")}
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-muted hover:bg-surface-2"
            onClick={() => {
              setDismissedLink(preview.url);
              setPreview(null);
            }}
          >
            <Icon name="close" size={16} />
          </button>
        </div>
      )}
      {(replyTo || editing) && (
        <div className="mb-1.5 flex items-center gap-3 rounded-xl border border-border bg-surface px-3 py-2">
          <span className="text-accent">
            <Icon name={editing ? "edit" : "reply"} size={18} />
          </span>
          <div className="min-w-0 flex-1 border-l-4 border-accent pl-2 text-[13px]">
            <div className="font-semibold text-accent">
              {editing
                ? t("Editando mensagem")
                : replyChat
                  ? t("Respondendo em particular a {0}", { 0: replyTo!.sender_name ?? t("Contato") })
                  : replyTo!.from_me
                    ? t("Respondendo a você")
                    : t("Respondendo a {0}", { 0: replyTo!.sender_name ?? "esta mensagem" })}
            </div>
            <div className="truncate text-muted">{plainText((editing ?? replyTo)!.body ?? (editing ?? replyTo)!.placeholder ?? "Mensagem")}</div>
          </div>
          <button type="button" aria-label={t("Cancelar")} title={t("Cancelar (Esc)")} className="flex h-7 w-7 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text" onClick={onCancel}>
            <Icon name="close" size={16} />
          </button>
        </div>
      )}
      {pollOpen && <Suspense fallback={null}><PollDialog chat={chat} onClose={() => setPollOpen(false)} onSent={() => setPollOpen(false)} /></Suspense>}
      {eventOpen && (
        <EventDialog
          chat={chat}
          onClose={() => setEventOpen(false)}
          onSent={() => {
            setEventOpen(false);
            onSent?.();
          }}
        />
      )}
      {camera && (
        <Suspense fallback={null}><CameraDialog
          onClose={() => setCamera(false)}
          onCaptured={(p) => {
            setCamera(false);
            setAttachments([p]);
          }}
        /></Suspense>
      )}
      {stickerMaker && (
        <Suspense fallback={null}><StickerMaker
          chat={chat}
          replyTo={replyTo?.id ?? null}
          replyChat={replyChat}
          onClose={() => setStickerMaker(false)}
          onSent={() => {
            setStickerMaker(false);
            onSent?.();
          }}
        /></Suspense>
      )}
      {scheduleOpen && (
        <ScheduleDialog
          chat={chat}
          initial={text}
          onClose={() => setScheduleOpen(false)}
          onScheduled={() => {
            setText("");
            void commands.setDraft(chat, "").catch(() => {});
          }}
        />
      )}
      {contactOpen && (
        <Suspense fallback={null}><ContactPickerDialog
          chat={chat}
          onClose={() => setContactOpen(false)}
          onSent={() => {
            setContactOpen(false);
            onSent?.();
          }}
        /></Suspense>
      )}
      {attachments && (
        <AttachmentDialog
          chat={chat}
          items={attachments}
          replyTo={replyTo}
          replyChat={replyChat}
          onClose={() => setAttachments(null)}
          onSent={() => onSent?.()}
        />
      )}
      {bigPaste && !recording && (
        <div className="mb-2 flex flex-wrap items-center gap-2 rounded-xl bg-surface px-3 py-2 text-sm shadow-[0_1px_2px_rgb(0_0_0/0.05)]" role="status">
          <Icon name="attach" size={16} />
          <span className="min-w-0 flex-1">{t("Texto longo colado ({0} caracteres). Enviar como arquivo .txt?", { 0: bigPaste.text.length.toLocaleString(currentLang()) })}</span>
          <button type="button" className="rounded-lg bg-accent px-2.5 py-1 text-xs font-medium text-on-accent hover:bg-accent-strong" onClick={pasteAsFile}>
            {t("Enviar como .txt")}
          </button>
          <button type="button" className="rounded-lg px-2.5 py-1 text-xs text-muted hover:bg-surface-2 hover:text-text" onClick={() => setBigPaste(null)}>
            {t("Manter na mensagem")}
          </button>
        </div>
      )}
      {recording ? (
        <div className="flex items-center gap-3 rounded-[22px] border border-border bg-surface py-1.5 pl-3 pr-1.5 shadow-[0_1px_2px_rgb(0_0_0/0.05)]" role="status" aria-live="polite">
          <button
            type="button"
            aria-label={t("Descartar gravação")}
            title={t("Descartar")}
            className="flex h-9 w-9 items-center justify-center rounded-full text-danger hover:bg-danger/10"
            onClick={() => void finishVoice(false)}
          >
            <Icon name="trash" size={19} />
          </button>
          <span className={`h-2.5 w-2.5 rounded-full ${recording.pausedAt == null ? "animate-pulse bg-danger" : "bg-muted"}`} aria-hidden />
          <span className="w-12 font-mono text-sm tabular-nums">{formatClock(recordedMs(recording, now) / 1000)}</span>
          {recording.pausedAt == null ? (
            <span className="h-1.5 flex-1 overflow-hidden rounded-full bg-surface-2" aria-hidden>
              <span className="block h-full rounded-full bg-accent transition-[width] duration-100" style={{ width: `${Math.min(100, level * 140)}%` }} />
            </span>
          ) : (
            <span className="flex flex-1 items-center gap-2 text-sm text-muted">
              {capture.current?.canPreview && (
                <button
                  type="button"
                  className="flex h-8 items-center gap-1.5 rounded-full px-3 text-text hover:bg-surface-2"
                  aria-label={previewing ? t("Parar de ouvir") : t("Ouvir a gravação")}
                  onClick={togglePreview}
                >
                  {previewing ? "■" : "▶"} {previewing ? t("Parar") : t("Ouvir")}
                </button>
              )}
              {t("Pausada")}
            </span>
          )}
          <button
            type="button"
            aria-label={recording.pausedAt == null ? t("Pausar gravação") : t("Continuar gravando")}
            title={recording.pausedAt == null ? t("Pausar") : t("Continuar gravando")}
            className="flex h-9 w-9 items-center justify-center rounded-full text-danger hover:bg-danger/10"
            onClick={togglePause}
          >
            {recording.pausedAt == null ? <span className="text-sm font-bold">❚❚</span> : <Icon name="mic" size={19} />}
          </button>
          <button
            type="button"
            aria-label={t("Enviar mensagem de voz")}
            title={t("Enviar")}
            className="flex h-9 w-9 items-center justify-center rounded-full bg-accent text-on-accent hover:bg-accent-strong"
            onClick={() => void finishVoice(true)}
          >
            <Icon name="send" size={18} />
          </button>
        </div>
      ) : (
      <div className="@container relative flex items-end gap-2 rounded-[22px] border border-border bg-surface py-1.5 pl-4 pr-1.5 shadow-[0_1px_2px_rgb(0_0_0/0.05)] focus-within:border-accent/60">
        {quickHits.length > 0 && (
          <ul role="listbox" aria-label={t("Respostas rápidas")} className="absolute bottom-full left-0 z-30 mb-2 max-h-72 w-80 list-none overflow-y-auto rounded-xl border border-border bg-surface p-1 shadow-xl">
            {quickHits.map((q, i) => (
              <li key={q.id}>
                <button
                  type="button"
                  role="option"
                  aria-selected={i === quickPick}
                  className={`flex w-full flex-col rounded-lg px-2 py-1.5 text-left text-sm ${i === quickPick ? "bg-surface-2" : "hover:bg-surface-2"}`}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    chooseQuick(q);
                  }}
                >
                  <span className="font-medium">/{q.shortcut}</span>
                  <span className="line-clamp-2 text-xs text-muted">{q.message}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
        {suggestions.length > 0 && (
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
                    chooseMention(m);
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
        )}
        {emojiOpen && (
          <Suspense fallback={null}><EmojiPicker
            onClose={() => setEmojiOpen(false)}
            onCreateSticker={() => {
              setEmojiOpen(false);
              setStickerMaker(true);
            }}
            onSticker={(st) => {
              setEmojiOpen(false);
              void commands
                .sendSticker(chat, st.chat, st.id, replyTo?.id ?? null, replyChat)
                .then(() => onSent?.())
                .catch((e: unknown) => setError(errorText(e)));
            }}
            onPick={(e) => {
              const r = insertAt(text, caret, e);
              setText(r.text);
              setCaret(r.caret);
              rememberEmoji(e);
              requestAnimationFrame(() => {
                ref.current?.focus();
                ref.current?.setSelectionRange(r.caret, r.caret);
              });
            }}
          /></Suspense>
        )}
        <button
          type="button"
          aria-label={t("Emojis")}
          title={t("Emojis")}
          aria-expanded={emojiOpen}
          className="-ml-2 flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
          onClick={() => setEmojiOpen((o) => !o)}
        >
          <Icon name="smile" size={20} />
        </button>
        {!editing && (
          <button
            type="button"
            aria-label={t("Anexar arquivos")}
            title={t("Anexar arquivos (ou arraste para a conversa)")}
            className="-ml-2 flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text disabled:opacity-50"
            disabled={preparing}
            onClick={() =>
              void commands
                .pickFiles()
                .then((p) => attach(p))
                .catch((e: unknown) => setError(errorText(e)))
            }
          >
            {preparing ? <span className="h-4 w-4 animate-spin rounded-full border-2 border-current border-t-transparent" /> : <Icon name="attach" size={20} />}
          </button>
        )}
        {!editing && (
          <span
            className="relative hidden shrink-0 @max-[30rem]:flex"
            onBlur={(e) => {
              if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setMore(false);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape" && more) {
                e.stopPropagation();
                setMore(false);
              }
            }}
          >
            <button
              type="button"
              aria-label={t("Mais opções")}
              title={t("Mais opções")}
              aria-haspopup="menu"
              aria-expanded={more}
              className="-ml-2 flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
              onClick={() => setMore((o) => !o)}
            >
              <Icon name="plus" size={20} />
            </button>
            {more && (
              <div role="menu" aria-label={t("Mais opções")} className="absolute bottom-full left-0 z-30 mb-2 w-52 rounded-xl border border-border bg-surface p-1 shadow-xl">
                {[
                  { icon: "camera" as const, label: t("Câmera"), run: () => setCamera(true) },
                  { icon: "poll" as const, label: t("Criar enquete"), run: () => setPollOpen(true) },
                  ...(group ? [{ icon: "calendar" as const, label: t("Criar evento"), run: () => setEventOpen(true) }] : []),
                  { icon: "contacts" as const, label: t("Enviar contato"), run: () => setContactOpen(true) },
                  { icon: "clock" as const, label: t("Agendar mensagem"), run: () => setScheduleOpen(true) },
                ].map((o) => (
                  <button
                    key={o.label}
                    type="button"
                    role="menuitem"
                    className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm text-text hover:bg-surface-2"
                    onClick={() => {
                      setMore(false);
                      o.run();
                    }}
                  >
                    <Icon name={o.icon} size={18} className="text-muted" />
                    {o.label}
                  </button>
                ))}
              </div>
            )}
          </span>
        )}
        {!editing && (
          <button
            type="button"
            aria-label={t("Câmera")}
            title={t("Tirar foto ou gravar vídeo pela câmera")}
            className="-ml-2 flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text @max-[30rem]:hidden"
            onClick={() => setCamera(true)}
          >
            <Icon name="camera" size={20} />
          </button>
        )}
        {!editing && (
          <button
            type="button"
            aria-label={t("Criar enquete")}
            title={t("Criar enquete")}
            className="-ml-2 flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text @max-[30rem]:hidden"
            onClick={() => setPollOpen(true)}
          >
            <Icon name="poll" size={20} />
          </button>
        )}
        {!editing && group && (
          <button
            type="button"
            aria-label={t("Criar evento")}
            title={t("Criar evento")}
            className="-ml-2 flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text @max-[30rem]:hidden"
            onClick={() => setEventOpen(true)}
          >
            <Icon name="calendar" size={20} />
          </button>
        )}
        {!editing && (
          <button
            type="button"
            aria-label={t("Enviar contato")}
            title={t("Enviar contato")}
            className="-ml-2 flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text @max-[30rem]:hidden"
            onClick={() => setContactOpen(true)}
          >
            <Icon name="contacts" size={20} />
          </button>
        )}
        {!editing && (
          <button
            type="button"
            aria-label={t("Agendar mensagem")}
            title={t("Agendar mensagem")}
            className="-ml-2 flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text @max-[30rem]:hidden"
            onClick={() => setScheduleOpen(true)}
          >
            <Icon name="clock" size={20} />
          </button>
        )}
        <textarea
          ref={ref}
          rows={1}
          value={text}
          disabled={!loaded}
          placeholder={t("Escreva uma mensagem")}
          spellCheck={prefs.spellcheck}
          aria-label={t("Mensagem")}
          className="max-h-[180px] min-h-[36px] min-w-0 flex-1 resize-none bg-transparent py-2 text-[length:calc(14.5px*var(--msg-scale,1))] leading-[1.4] text-text outline-none placeholder:truncate placeholder:text-muted"
          onChange={(e) => {
            let value = e.target.value;
            let at = e.target.selectionStart ?? value.length;
            // ":)" seguido de espaço vira 🙂 (configuração).
            const r = prefs.emoji_replace ? replaceEmojiShortcut(value, at) : null;
            if (r) {
              value = r.text;
              at = r.caret;
              requestAnimationFrame(() => ref.current?.setSelectionRange(at, at));
            }
            setText(value);
            setCaret(at);
            setMentionClosed(false);
            setPick(0);
            setQuickClosed(false);
            setQuickPick(0);
            if (!editing) latest.current = value;
            if (value && !editing) typing();
          }}
          onPaste={(e) => {
            // Imagem colada da área de transferência (C27): vai para a prévia de envio.
            const file = Array.from(e.clipboardData.files).find((f) => f.type.startsWith("image/"));
            // Texto muito grande: cola normalmente e oferece mandar como arquivo .txt.
            const pasted = file ? "" : e.clipboardData.getData("text/plain");
            if (!file && !editing && isLongPaste(pasted)) setBigPaste({ text: pasted, before: text });
            if (!file || editing) return;
            e.preventDefault();
            const ext = file.type === "image/png" ? "png" : file.type === "image/webp" ? "webp" : "jpg";
            setPreparing(true);
            void file
              .arrayBuffer()
              .then((b) => commands.prepareMediaBytes(`imagem colada.${ext}`, Array.from(new Uint8Array(b))))
              .then((p) => setAttachments([p]))
              .catch((err: unknown) => setError(String(err)))
              .finally(() => setPreparing(false));
          }}
          onSelect={(e) => setCaret(e.currentTarget.selectionStart ?? 0)}
          onKeyDown={(e) => {
            if (quickHits.length > 0) {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                const d = e.key === "ArrowDown" ? 1 : -1;
                setQuickPick((p) => (p + d + quickHits.length) % quickHits.length);
                return;
              }
              if (e.key === "Enter" || e.key === "Tab") {
                e.preventDefault();
                chooseQuick(quickHits[Math.min(quickPick, quickHits.length - 1)]!);
                return;
              }
              if (e.key === "Escape") {
                e.preventDefault();
                setQuickClosed(true);
                return;
              }
            }
            if (suggestions.length > 0) {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                const d = e.key === "ArrowDown" ? 1 : -1;
                setPick((p) => (p + d + suggestions.length) % suggestions.length);
                return;
              }
              if (e.key === "Enter" || e.key === "Tab") {
                e.preventDefault();
                chooseMention(suggestions[Math.min(pick, suggestions.length - 1)]!);
                return;
              }
              if (e.key === "Escape") {
                e.preventDefault();
                setMentionClosed(true);
                return;
              }
            }
            if (e.key === "Escape" && (replyTo || editing)) {
              e.preventDefault();
              onCancel?.();
            }
            if (sendsOnKey(prefs.enter_sends, { key: e.key, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, composing: e.nativeEvent.isComposing })) {
              e.preventDefault();
              void send();
            }
          }}
        />
        {!editing && !text.trim() ? (
          <button
            type="button"
            aria-label={t("Gravar mensagem de voz")}
            title={t("Gravar mensagem de voz")}
            className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-accent text-on-accent transition-colors hover:bg-accent-strong"
            onClick={() => void startVoice()}
          >
            <Icon name="mic" size={19} />
          </button>
        ) : (
        <button
          type="button"
          aria-label={editing ? t("Salvar edição") : t("Enviar")}
          title={`${editing ? t("Salvar edição") : t("Enviar")} (${prefs.enter_sends ? "Enter" : "Ctrl+Enter"})`}
          className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-accent text-on-accent transition-colors hover:bg-accent-strong disabled:bg-surface-2 disabled:text-muted"
          disabled={!text.trim() || sending || tooLong}
          onClick={() => void send()}
        >
          <Icon name={editing ? "check" : "send"} size={18} />
        </button>
        )}
      </div>
      )}
      {tooLong && <p className="m-0 mt-1 text-xs text-danger">{t("Mensagem longa demais (máximo de 65 536 caracteres).")}</p>}
    </footer>
  );
}
