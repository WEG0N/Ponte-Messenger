// Balão de mensagem (Fase 5b): citação, reações, editada, apagada, favorita e o menu de ações.
// Cada ação chama o núcleo, que aplica as regras do app oficial (prazos de editar e apagar).
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { commands, type MessageAction, type MessageView } from "../../lib/ipc/bindings";
import { formatMessageTime } from "../../lib/format";
import { plainText } from "../../lib/formatting";
import { Icon, type IconName } from "../../ui/Icon";
import { ForwardDialog } from "./ForwardDialog";
import { ReceiptsDialog } from "../groups/ReceiptsDialog";
import { AlbumGrid, MediaBlock } from "./MediaBlock";
import { PollBlock } from "./PollBlock";
import { EventBlock } from "./EventBlock";
import { CardBlock, ChoiceButtons, LinkPreview } from "./CardBlock";
import { RichText } from "./RichText";
import { SmartActions } from "./SmartActions";
import { StatusIcon } from "./StatusIcon";
import { errorText, plural, t } from "../../lib/i18n";
import { rememberEmoji } from "../../lib/emojis";
import { placeNear, ReactionsPanel } from "./ReactionsPanel";
import { hideKey, later } from "../../lib/undo";

// O seletor completo de emojis só carrega quando alguém reage com outro emoji.
const EmojiPicker = lazy(() => import("./EmojiPicker").then((x) => ({ default: x.EmojiPicker })));

export const QUICK_REACTIONS = ["👍", "❤️", "😂", "😮", "😢", "🙏"];
const EDIT_WINDOW_MS = 15 * 60 * 1000;
const REVOKE_WINDOW_MS = 2 * 24 * 60 * 60 * 1000;

/** Ações disponíveis para a mensagem agora (mesmas regras que o núcleo confere). */
/** `group`: a conversa é um grupo; `groupAdmin`: esta conta é admin dele (apaga para todos a mensagem de outros, C08). */
export function availableActions(m: MessageView, now = Date.now(), opts: { group?: boolean; groupAdmin?: boolean } = {}) {
  // "Aguardando esta mensagem" (C20) ainda não tem conteúdo: nada a fazer com ela até chegar.
  const sent = m.status !== "pending" && !m.failed && m.kind !== "pending";
  const age = now - (m.ts_ms ?? 0);
  return {
    react: !m.revoked && sent,
    reply: !m.revoked && sent,
    edit: m.from_me && !m.revoked && sent && m.kind === "text" && age <= EDIT_WINDOW_MS,
    revoke: (m.from_me || !!opts.groupAdmin) && !m.revoked && sent && age <= REVOKE_WINDOW_MS,
    star: !m.revoked && sent,
    copy: !m.revoked && !m.view_once && !!m.body,
    info: !!opts.group && m.from_me && !m.revoked && sent,
  };
}

/** Prazos para fixar (C11), os mesmos do núcleo. */
const PIN_OPTIONS = [
  { secs: 86_400, label: t("24 horas") },
  { secs: 604_800, label: t("7 dias") },
  { secs: 2_592_000, label: t("30 dias") },
];

function MenuItem({ icon, label, danger, onClick }: { icon: IconName; label: string; danger?: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      role="menuitem"
      className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left text-sm hover:bg-surface-2 ${danger ? "text-danger" : ""}`}
      onClick={onClick}
    >
      <Icon name={icon} size={17} />
      {label}
    </button>
  );
}

export function Bubble({
  m,
  chat,
  onError,
  onReply,
  onEdit,
  group = false,
  groupAdmin = false,
  pinned = false,
  highlight = false,
  onJump,
  onReplyPrivately,
  onOpenChat,
  selecting = false,
  selected = false,
  onToggleSelect,
  album,
}: {
  m: MessageView;
  chat: string;
  group?: boolean;
  groupAdmin?: boolean;
  /** A mensagem está fixada na conversa (C11). */
  pinned?: boolean;
  /** Destaque breve depois de pular até ela (C03, C11). */
  highlight?: boolean;
  /** Pular até outra mensagem da conversa (a respondida, C03). */
  onJump?: (id: string) => void;
  /** Responder em particular (C04): mensagem de grupo de outra pessoa → conversa com ela. */
  onReplyPrivately?: (m: MessageView) => void;
  /** Abrir outra conversa (o "Conversar" do contato compartilhado, C24). */
  onOpenChat?: (jid: string) => void;
  /** Seleção múltipla (C22): clicar marca ou desmarca em vez de abrir. */
  selecting?: boolean;
  selected?: boolean;
  onToggleSelect?: (m: MessageView) => void;
  /** Álbum (D02): esta mensagem abre a grade com todos os itens. */
  album?: MessageView[];
  onError: (e: string) => void;
  onReply: (m: MessageView) => void;
  onEdit: (m: MessageView) => void;
}) {
  const [retrying, setRetrying] = useState(false);
  const [menu, setMenu] = useState<null | "actions" | "react" | "emoji" | "delete" | "pin" | "report">(null);
  // Onde abrir o seletor de emojis da reação e o painel de quem reagiu (fixos na janela, fora da rolagem).
  const [anchor, setAnchor] = useState<DOMRect | null>(null);
  const [panel, setPanel] = useState<DOMRect | null>(null);
  const [forwarding, setForwarding] = useState(false);
  const [info, setInfo] = useState(false);
  // Tradução neste computador (0.1.14): só na tela, nada é guardado.
  const [translation, setTranslation] = useState<string | null>(null);
  const [translating, setTranslating] = useState(false);
  const translatable = !m.revoked && !m.view_once && !!(m.body ?? m.transcript);
  const translate = () => {
    setMenu(null);
    setTranslating(true);
    commands
      .translateText(m.body ?? m.transcript ?? "", null)
      .then(setTranslation)
      .catch((e: unknown) => onError(errorText(e)))
      .finally(() => setTranslating(false));
  };
  const ref = useRef<HTMLDivElement>(null);
  const can = availableActions(m, Date.now(), { group, groupAdmin });

  useEffect(() => {
    if (!menu) return;
    const close = (e: MouseEvent) => {
      // Painéis abertos fora do balão (seletor de emojis) cuidam de fechar sozinhos.
      if ((e.target as Element | null)?.closest?.("[data-popover]")) return;
      if (ref.current && !ref.current.contains(e.target as Node)) setMenu(null);
    };
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setMenu(null);
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", esc);
    };
  }, [menu]);

  async function act(action: MessageAction) {
    setMenu(null);
    try {
      await commands.messageAction(chat, m.id, action);
    } catch (e) {
      onError(errorText(e));
    }
  }

  async function retry() {
    setRetrying(true);
    try {
      await commands.retrySend(chat, m.id);
    } catch (e) {
      onError(errorText(e));
    } finally {
      setRetrying(false);
    }
  }

  const mine = m.reactions.find((r) => r.mine)?.emoji;
  const toggleReaction = (emoji: string) => void act({ kind: "react", emoji: mine === emoji ? "" : emoji });
  const side = m.from_me ? "right-full mr-1" : "left-full ml-1";
  // Mensagem que acabou de chegar ou de ser enviada sobe com uma animação; as antigas aparecem paradas.
  const [fresh] = useState(() => Date.now() - (m.ts_ms ?? 0) < 15_000);

  // Linha de sistema do grupo (C21, F10): centralizada, sem menu.
  if (m.kind === "system") {
    return (
      <div className="my-1 flex justify-center">
        <span className="max-w-[80%] rounded-lg bg-surface px-3 py-1 text-center text-xs text-muted shadow-[0_1px_1px_rgb(0_0_0/0.05)]">
          {m.body ?? t("Mudança no grupo")}
        </span>
      </div>
    );
  }

  return (
    <div
      className={`group relative flex flex-col ${fresh ? "anim-msg" : ""} ${m.from_me ? "items-end" : "items-start"} ${selecting ? "cursor-pointer pl-8" : ""} ${selected ? "rounded-lg bg-accent/10" : ""}`}
      onClickCapture={
        selecting
          ? (e) => {
              e.preventDefault();
              e.stopPropagation();
              onToggleSelect?.(m);
            }
          : undefined
      }
    >
      {selecting && (
        <span
          role="checkbox"
          aria-checked={selected}
          aria-label={t("Selecionar mensagem")}
          className={`absolute left-1 top-3 flex h-5 w-5 items-center justify-center rounded border-2 ${selected ? "border-accent bg-accent text-on-accent" : "border-muted"}`}
        >
          {selected && <Icon name="check" size={13} />}
        </span>
      )}
      <div ref={ref} data-private className="relative max-w-[min(68%,560px)]">
        <div
          className={`px-3 pb-1.5 pt-2 text-[length:calc(14.5px*var(--msg-scale,1))] leading-[1.4] shadow-[0_1px_1px_rgb(0_0_0/0.06)] transition-shadow ${highlight ? "ring-2 ring-accent" : ""} ${
            m.from_me
              ? "rounded-bubble rounded-br-md bg-bubble-out text-bubble-out-text"
              : "rounded-bubble rounded-bl-md bg-bubble-in text-bubble-in-text"
          }`}
        >
          {!m.from_me && m.sender_name && (
            <div className="mb-0.5 flex items-center gap-1.5 text-xs">
              <span className="font-semibold text-accent">{m.sender_name}</span>
              {m.sender_label && <span className="rounded bg-black/5 px-1.5 text-[11px] opacity-80">{m.sender_label}</span>}
            </div>
          )}
          {m.forwarded && (
            <div className="mb-0.5 inline-flex items-center gap-1 text-xs italic opacity-75">
              <Icon name="forward" size={13} />
              {m.forwarded_many ? t("Encaminhada com frequência") : t("Encaminhada")}
            </div>
          )}
          {m.quoted && (
            <div
              role={onJump ? "button" : undefined}
              tabIndex={onJump ? 0 : undefined}
              title={onJump ? t("Ir para a mensagem respondida") : undefined}
              className={`mb-1.5 rounded-lg border-l-4 border-accent bg-black/5 px-2 py-1 text-[13px] ${onJump ? "cursor-pointer hover:bg-black/10" : ""}`}
              onClick={() => m.quoted && onJump?.(m.quoted.id)}
              onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && m.quoted && onJump?.(m.quoted.id)}
            >
              <div className="font-semibold text-accent">
                {m.quoted.from_me ? t("Você") : (m.quoted.sender_name ?? t("Contato"))}
                {m.quoted.status && <span className="font-normal opacity-80"> {t("· Status")}</span>}
                {m.quoted.remote_name && <span className="font-normal opacity-80"> · {m.quoted.remote_name}</span>}
              </div>
              <div className="line-clamp-2 opacity-80">{m.quoted.preview ? plainText(m.quoted.preview) : t("Mensagem")}</div>
            </div>
          )}
          {m.card?.kind === "link" && !m.revoked && <LinkPreview {...m.card} />}
          {m.media && !m.revoked && (album ? <AlbumGrid chat={chat} items={album} onError={onError} /> : <MediaBlock chat={chat} m={m} onError={onError} />)}
          {m.view_once && !m.revoked ? (
            <span className="inline-flex flex-col gap-0.5">
              <span className="inline-flex items-center gap-1.5 font-medium">
                <span aria-hidden className="flex h-5 w-5 items-center justify-center rounded-full border-2 border-current text-[10px] font-bold">1</span>
                {m.placeholder}
              </span>
              {!m.from_me && <span className="text-xs opacity-75">{t("Abra no celular para ver.")}</span>}
            </span>
          ) : m.card && m.card.kind !== "link" && m.card.kind !== "choices" && !m.revoked ? (
            <CardBlock card={m.card} onOpenChat={onOpenChat} />
          ) : m.kind === "event" && !m.revoked ? (
            <EventBlock chat={chat} id={m.id} fallback={m.body ?? null} onError={onError} />
          ) : m.kind === "poll" && !m.revoked ? (
            <PollBlock chat={chat} id={m.id} fallback={m.body ?? null} onError={onError} />
          ) : m.revoked ? (
            <i className="inline-flex items-center gap-1.5 opacity-75">
              <Icon name="ban" size={15} />
              {m.placeholder}
            </i>
          ) : m.kind === "pending" ? (
            <i className="inline-flex items-center gap-1.5 opacity-75" title={t("O WhatsApp pede a mensagem de novo ao aparelho de quem mandou.")}>
              <Icon name="refresh" size={15} />
              {m.placeholder}
            </i>
          ) : m.body ? (
            <RichText text={m.body} mentions={m.mentions} />
          ) : m.media ? null : (
            <i className="opacity-80">{m.placeholder ?? t("Mensagem")}</i>
          )}
          {(translating || translation != null) && (
            <div className="mt-1 border-l-2 border-current/30 pl-2 text-[13px]" aria-live="polite">
              {translating ? (
                <i className="opacity-80">{t("Traduzindo…")}</i>
              ) : (
                <>
                  <span className="whitespace-pre-wrap">{translation}</span>
                  <button type="button" className="ml-2 text-[11px] opacity-70 hover:underline" onClick={() => setTranslation(null)}>
                    {t("Ocultar tradução")}
                  </button>
                </>
              )}
            </div>
          )}
          {m.body && !m.revoked && m.kind !== "pending" && <SmartActions text={m.body} at={m.ts_ms} onError={onError} />}
          {m.card?.kind === "choices" && !m.revoked && <ChoiceButtons chat={chat} id={m.id} card={m.card} mine={m.from_me} onError={onError} />}
          <span
            className={`float-right ml-3 mt-1.5 inline-flex translate-y-0.5 items-center gap-1 text-[11px] ${
              m.from_me ? "text-bubble-out-meta" : "text-muted"
            }`}
          >
            {pinned && <Icon name="pin" size={12} aria-label={t("Fixada")} role="img" />}
            {m.starred && <Icon name="star" size={12} aria-label={t("Favorita")} role="img" />}
            {m.edited && <span>{t("Editada")}</span>}
            {formatMessageTime(m.ts_ms)}
            {m.from_me && m.status && <StatusIcon status={m.status} failed={m.failed} onOut />}
          </span>
        </div>

        {/* Ações ao passar o mouse */}
        {(can.react || can.reply || can.star || can.copy || m.from_me) && (
          <div className={`absolute top-1 ${side} flex items-center gap-0.5 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100 ${menu ? "opacity-100" : ""}`}>
            {can.react && (
              <button type="button" aria-label={t("Reagir")} title={t("Reagir")} className="flex h-7 w-7 items-center justify-center rounded-full text-muted hover:bg-surface hover:text-text" onClick={() => setMenu(menu === "react" ? null : "react")}>
                <Icon name="smile" size={17} />
              </button>
            )}
            {can.reply && (
              <button type="button" aria-label={t("Responder")} title={t("Responder")} className="flex h-7 w-7 items-center justify-center rounded-full text-muted hover:bg-surface hover:text-text" onClick={() => onReply(m)}>
                <Icon name="reply" size={17} />
              </button>
            )}
            <button type="button" aria-label={t("Mais ações")} title={t("Mais ações")} className="flex h-7 w-7 items-center justify-center rounded-full text-muted hover:bg-surface hover:text-text" onClick={() => setMenu(menu === "actions" ? null : "actions")}>
              <Icon name="more" size={17} />
            </button>
          </div>
        )}

        {menu === "react" && (
          <div role="menu" className={`absolute -top-11 z-30 flex gap-0.5 rounded-full border border-border bg-surface p-1 shadow-xl ${m.from_me ? "right-0" : "left-0"}`}>
            {[...QUICK_REACTIONS, ...(mine && !QUICK_REACTIONS.includes(mine) ? [mine] : [])].map((e) => (
              <button
                key={e}
                type="button"
                role="menuitem"
                aria-label={t("Reagir com {0}", { 0: e })}
                className={`flex h-9 w-9 items-center justify-center rounded-full text-xl hover:bg-surface-2 ${mine === e ? "bg-accent-soft" : ""}`}
                onClick={() => toggleReaction(e)}
              >
                {e}
              </button>
            ))}
            <button
              type="button"
              role="menuitem"
              aria-label={t("Reagir com outro emoji")}
              title={t("Reagir com outro emoji")}
              className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
              onClick={(ev) => {
                setAnchor(ev.currentTarget.getBoundingClientRect());
                setMenu("emoji");
              }}
            >
              <Icon name="plus" size={20} />
            </button>
          </div>
        )}

        {menu === "emoji" &&
          anchor &&
          createPortal(
            <div data-popover>
              <Suspense fallback={null}>
                <EmojiPicker
                  className=""
                  style={placeNear(anchor, 352, 400, m.from_me)}
                  label={t("Reagir com outro emoji")}
                  onPick={(e) => {
                    rememberEmoji(e);
                    toggleReaction(e);
                  }}
                  onClose={() => setMenu(null)}
                />
              </Suspense>
            </div>,
            document.body,
          )}

        {menu === "actions" && (
          <div role="menu" className={`absolute top-8 z-30 w-56 rounded-xl border border-border bg-surface p-1 shadow-xl ${m.from_me ? "right-0" : "left-0"}`}>
            {can.reply && <MenuItem icon="reply" label={t("Responder")} onClick={() => (setMenu(null), onReply(m))} />}
            {onToggleSelect && <MenuItem icon="check" label={t("Selecionar")} onClick={() => (setMenu(null), onToggleSelect(m))} />}
            {can.reply && group && !m.from_me && m.sender?.endsWith("@s.whatsapp.net") && onReplyPrivately && (
              <MenuItem icon="reply" label={t("Responder em particular")} onClick={() => (setMenu(null), onReplyPrivately(m))} />
            )}
            {can.copy && (
              <MenuItem
                icon="copy"
                label={t("Copiar texto")}
                onClick={() => {
                  setMenu(null);
                  void navigator.clipboard.writeText(m.body ?? "").catch((e: unknown) => onError(errorText(e)));
                }}
              />
            )}
            {translatable && translation == null && <MenuItem icon="translate" label={t("Traduzir")} onClick={translate} />}
            {m.media && (m.media.kind === "voice_note" || m.media.kind === "audio") && !m.revoked && (
              <MenuItem
                icon="download"
                label={t("Salvar como MP3")}
                onClick={() => {
                  setMenu(null);
                  void commands.saveVoiceMp3(chat, m.id).catch((e: unknown) => onError(errorText(e)));
                }}
              />
            )}
            {can.reply && (m.body || m.media) && (
              <MenuItem icon="forward" label={t("Encaminhar")} onClick={() => (setMenu(null), setForwarding(true))} />
            )}
            {can.edit && <MenuItem icon="edit" label={t("Editar")} onClick={() => (setMenu(null), onEdit(m))} />}
            {can.info && <MenuItem icon="info" label={t("Dados da mensagem")} onClick={() => (setMenu(null), setInfo(true))} />}
            {can.star && (
              <MenuItem icon="star" label={m.starred ? t("Desfavoritar") : t("Favoritar")} onClick={() => void act({ kind: "star", starred: !m.starred })} />
            )}
            {can.star && (
              <MenuItem
                icon="pin"
                label={pinned ? t("Desafixar") : t("Fixar…")}
                onClick={() => (pinned ? void act({ kind: "pin", secs: 0 }) : setMenu("pin"))}
              />
            )}
            {!m.from_me && !m.revoked && <MenuItem icon="alert" label={t("Denunciar…")} danger onClick={() => setMenu("report")} />}
            <MenuItem icon="trash" label={t("Apagar…")} danger onClick={() => setMenu("delete")} />
          </div>
        )}

        {menu === "report" && (
          <div role="menu" className={`absolute top-8 z-30 w-72 rounded-xl border border-border bg-surface p-1 shadow-xl ${m.from_me ? "right-0" : "left-0"}`}>
            <p className="m-0 px-3 pt-2 text-sm font-medium">{t("Denunciar esta mensagem?")}</p>
            <p className="m-0 px-3 pb-2 text-xs text-muted">{t("A mensagem e quem a enviou vão para análise do WhatsApp. Ninguém é avisado.")}</p>
            <MenuItem
              icon="alert"
              label={t("Denunciar")}
              danger
              onClick={() => {
                setMenu(null);
                void commands.report(chat, m.id, "message", false).catch((e: unknown) => onError(errorText(e)));
              }}
            />
            {!group && (
              <MenuItem
                icon="ban"
                label={t("Denunciar e bloquear")}
                danger
                onClick={() => {
                  setMenu(null);
                  void commands.report(chat, m.id, "message", true).catch((e: unknown) => onError(errorText(e)));
                }}
              />
            )}
            <MenuItem icon="close" label={t("Cancelar")} onClick={() => setMenu(null)} />
          </div>
        )}

        {menu === "pin" && (
          <div role="menu" className={`absolute top-8 z-30 w-56 rounded-xl border border-border bg-surface p-1 shadow-xl ${m.from_me ? "right-0" : "left-0"}`}>
            <p className="m-0 px-3 py-2 text-sm font-medium">{t("Fixar por quanto tempo?")}</p>
            {PIN_OPTIONS.map((o) => (
              <MenuItem key={o.secs} icon="pin" label={o.label} onClick={() => void act({ kind: "pin", secs: o.secs })} />
            ))}
            <MenuItem icon="close" label={t("Cancelar")} onClick={() => setMenu(null)} />
          </div>
        )}

        {menu === "delete" && (
          <div role="menu" className={`absolute top-8 z-30 w-64 rounded-xl border border-border bg-surface p-1 shadow-xl ${m.from_me ? "right-0" : "left-0"}`}>
            <p className="m-0 px-3 py-2 text-sm font-medium">{t("Apagar mensagem?")}</p>
            <MenuItem
              icon="trash"
              label={t("Apagar para mim")}
              danger
              onClick={() => {
                // Some na hora; só apaga de verdade se não desfizer em alguns segundos.
                setMenu(null);
                later(t("Mensagem apagada"), () => commands.messageAction(chat, m.id, { kind: "delete_for_me" }), {
                  hide: [hideKey(chat, m.id)],
                  onError: (e) => onError(errorText(e)),
                });
              }}
            />
            {can.revoke && <MenuItem icon="ban" label={t("Apagar para todos")} danger onClick={() => void act({ kind: "revoke" })} />}
            <MenuItem icon="close" label={t("Cancelar")} onClick={() => setMenu(null)} />
          </div>
        )}
      </div>

      {forwarding && <ForwardDialog chat={chat} ids={[m.id]} onClose={() => setForwarding(false)} />}
      {panel && (
        <ReactionsPanel
          chat={chat}
          id={m.id}
          anchor={panel}
          alignRight={m.from_me}
          version={m.reactions.map((r) => `${r.emoji}${r.count}${r.mine ? "*" : ""}`).join()}
          onRemoveMine={() => mine && toggleReaction(mine)}
          onClose={() => setPanel(null)}
        />
      )}
      {info && <ReceiptsDialog chat={chat} id={m.id} onClose={() => setInfo(false)} />}
      {m.reactions.length > 0 && (
        <div className={`-mt-1.5 flex flex-wrap gap-1 ${m.from_me ? "mr-2 justify-end" : "ml-2"}`}>
          {m.reactions.map((r) => (
            <button
              key={r.emoji}
              type="button"
              title={t("Ver quem reagiu")}
              aria-label={`${r.emoji} ${plural(r.count, "{n} reação", "{n} reações")}. ${t("Ver quem reagiu")}`}
              className={`inline-flex items-center gap-1 rounded-full border px-1.5 py-0.5 text-xs shadow-sm ${
                r.mine ? "border-accent bg-accent-soft" : "border-border bg-surface"
              }`}
              onClick={(ev) => setPanel(ev.currentTarget.parentElement!.getBoundingClientRect())}
            >
              <span className="text-sm leading-none">{r.emoji}</span>
              {r.count > 1 && <span className="text-muted">{r.count}</span>}
            </button>
          ))}
        </div>
      )}

      {m.failed && (
        <button
          type="button"
          className="mt-1 inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium text-danger hover:bg-danger/10 disabled:opacity-50"
          disabled={retrying}
          onClick={() => void retry()}
        >
          <Icon name="refresh" size={13} />
          {t("Não enviada. Tentar de novo")}
        </button>
      )}
    </div>
  );
}
