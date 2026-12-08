// Lista de conversas (B01, B07, B03): virtualizada, com busca, filtros, arquivadas e menu de ações.
import { useCallback, useEffect, useRef, useState } from "react";
import { ProfileCard } from "./ProfileCard";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import { labelColor } from "../../lib/quickReplies";
import { requestJump } from "../../lib/unread";
import { commands, events, type ChatFilter, type ChatList as Data, type ChatListView, type ChatSummary, type SearchHit, type SearchKind } from "../../lib/ipc/bindings";
import { formatChatTime, isMuted } from "../../lib/format";
import { plainText } from "../../lib/formatting";
import { activityLabel, useActivity } from "../../lib/activity";
import { JoinGroupDialog } from "../groups/JoinGroupDialog";
import { NewGroupDialog } from "../groups/NewGroupDialog";
import { Icon } from "../../ui/Icon";
import { Avatar } from "./Avatar";
import { ChatMenu } from "./ChatMenu";
import { StatusIcon } from "./StatusIcon";
import { arrowStep, setListedChats } from "../../lib/shortcuts";
import { errorText, plural, t } from "../../lib/i18n";
import { pickActions, pickChats } from "../../lib/chatPick";
import { done } from "../../lib/undo";

const FILTERS: { id: ChatFilter; label: string }[] = [
  { id: "all", label: t("Tudo") },
  { id: "unread", label: t("Não lidas") },
  { id: "groups", label: t("Grupos") },
  { id: "favorites", label: t("Favoritas") },
];

function preview(c: ChatSummary): string {
  const m = c.last_message;
  if (!m) return "";
  const p = m.preview ? plainText(m.preview).replace(/\s+/g, " ") : "Mensagem";
  // Em grupos, o autor aparece; nas diretas, o ícone de entrega já diz que é sua.
  return m.from_me && c.kind === "group" ? t("Você: {0}", { 0: p }) : p;
}

/** Barra das conversas marcadas: ler, silenciar ou arquivar todas de uma vez. */
function PickBar({ chats, onDone, onError }: { chats: ChatSummary[]; onDone: () => void; onError: (e: string) => void }) {
  const [busy, setBusy] = useState(false);
  const can = pickActions(chats);
  const all = async (action: Parameters<typeof commands.chatAction>[1], undo?: { label: string; back: Parameters<typeof commands.chatAction>[1] }) => {
    setBusy(true);
    const jids = chats.map((c) => c.jid);
    try {
      for (const j of jids) await commands.chatAction(j, action);
      if (undo) done(undo.label, () => Promise.all(jids.map((j) => commands.chatAction(j, undo.back))).then(() => {}), (e) => onError(errorText(e)));
      onDone();
    } catch (e) {
      onError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const btn = "inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs font-medium hover:bg-surface disabled:opacity-50";
  return (
    <div className="mx-3 mb-2 flex flex-wrap items-center gap-1 rounded-xl bg-surface-2 px-2 py-1.5" role="toolbar" aria-label={t("Conversas marcadas")}>
      <button type="button" className="rounded-lg p-1 text-muted hover:bg-surface" aria-label={t("Desmarcar todas")} title={t("Desmarcar todas (Esc)")} onClick={onDone}>
        <Icon name="close" size={16} />
      </button>
      <span className="mr-auto text-xs font-medium">{plural(chats.length, "{n} marcada", "{n} marcadas")}</span>
      <button type="button" className={btn} disabled={busy} onClick={() => void all({ kind: "mark_read", read: can.read })}>
        <Icon name="check" size={14} /> {can.read ? t("Marcar como lidas") : t("Marcar como não lidas")}
      </button>
      <button type="button" className={btn} disabled={busy} onClick={() => void all({ kind: "mute", until_ms: Date.now() + 8 * 3600_000 })}>
        <Icon name="muted" size={14} /> {t("Silenciar 8 h")}
      </button>
      <button
        type="button"
        className={btn}
        disabled={busy}
        onClick={() =>
          void all(
            { kind: "archive", archived: !can.archived },
            can.archived ? undefined : { label: plural(chats.length, "{n} conversa arquivada", "{n} conversas arquivadas"), back: { kind: "archive", archived: false } },
          )
        }
      >
        <Icon name="archive" size={14} /> {can.archived ? t("Desarquivar") : t("Arquivar")}
      </button>
    </div>
  );
}

function Row({
  chat,
  selected,
  picked = false,
  onOpen,
  onPick,
  onError,
}: {
  chat: ChatSummary;
  selected: boolean;
  picked?: boolean;
  onOpen: () => void;
  /** Ctrl/Shift+clique (ou clique com alguma marcada): marca em vez de abrir. Devolve `true` se tratou. */
  onPick?: (e: React.MouseEvent) => boolean;
  onError: (e: string) => void;
}) {
  const [card, setCard] = useState<{ x: number; y: number } | null>(null);
  const [menu, setMenu] = useState(false);
  const muted = isMuted(chat.muted_until_ms);
  const badge = chat.unread > 0 ? String(chat.unread) : chat.marked_unread ? "" : null;
  const activity = useActivity(chat.jid);
  const last = chat.last_message;
  return (
    <div className="px-2">
      <div
        className={`group relative flex h-[72px] cursor-pointer items-center gap-3 rounded-xl px-2.5 transition-colors ${
          picked ? "bg-accent-soft ring-2 ring-inset ring-accent" : selected ? "bg-accent-soft" : "hover:bg-surface-2"
        }`}
        onClick={(e) => {
          if (onPick?.(e)) return;
          onOpen();
        }}
        aria-selected={picked || undefined}
        onContextMenu={(e) => {
          e.preventDefault();
          setMenu(true);
        }}
        role="button"
        tabIndex={0}
        data-private
        data-chat-row
        aria-label={t("Conversa com {0}", { 0: chat.title })}
        aria-current={selected ? "true" : undefined}
        onKeyDown={(e) => e.key === "Enter" && onOpen()}
      >
        <button
          type="button"
          className="relative shrink-0 rounded-full focus-visible:outline focus-visible:outline-2 focus-visible:outline-accent"
          aria-label={t("Ver perfil de {0}", { 0: chat.title })}
          title={t("Ver perfil")}
          onClick={(e) => {
            e.stopPropagation();
            const r = e.currentTarget.getBoundingClientRect();
            setCard({ x: r.right + 8, y: r.top });
          }}
          onKeyDown={(e) => e.stopPropagation()}
        >
          <Avatar id={chat.jid} name={chat.title} size={48} group={chat.kind === "group"} />
          {picked && (
            <span className="absolute left-9 top-11 flex h-5 w-5 items-center justify-center rounded-full bg-accent text-on-accent ring-2 ring-surface" aria-hidden>
              <Icon name="check" size={13} />
            </span>
          )}
        </button>
        <div className="min-w-0 flex-1">
          {chat.community && <div className="truncate text-[11px] leading-tight text-muted">{chat.community}</div>}
          <div className="flex items-baseline justify-between gap-2">
            <span className={`truncate text-[15px] ${badge != null ? "font-semibold" : "font-medium"}`}>{chat.title}</span>
            <span className={`shrink-0 text-xs ${badge != null && !muted ? "font-semibold text-accent" : "text-muted"}`}>
              {formatChatTime(chat.last_activity_ms)}
            </span>
          </div>
          <div className="mt-0.5 flex items-center justify-between gap-2">
            {activity ? (
              <span className="truncate text-[13px] font-medium text-accent">{activityLabel(activity)}</span>
            ) : (
              <span className="flex min-w-0 items-center gap-1 text-[13px] text-muted">
                {last?.from_me && last.status && <StatusIcon status={last.status} failed={last.failed} />}
                <span className="truncate">{preview(chat)}</span>
              </span>
            )}
            <span className="flex shrink-0 items-center gap-1 text-muted">
              {muted && <Icon name="muted" size={15} aria-label={t("Silenciada")} role="img" />}
              {chat.pinned && <Icon name="pin" size={15} aria-label={t("Fixada")} role="img" />}
              {badge != null && (
                <span
                  className={`inline-flex h-5 min-w-5 items-center justify-center rounded-full px-1.5 text-[11px] font-semibold ${
                    muted ? "bg-muted/70 text-surface" : "bg-accent text-on-accent"
                  }`}
                  aria-label={badge ? t("{0} não lidas", { 0: badge }) : t("marcada como não lida")}
                >
                  {badge}
                </span>
              )}
              <button
                type="button"
                className={`flex h-7 w-7 items-center justify-center rounded-lg hover:bg-surface hover:text-text ${menu ? "" : "opacity-0 group-hover:opacity-100 focus:opacity-100"}`}
                aria-label={t("Ações da conversa")}
                onClick={(e) => {
                  e.stopPropagation();
                  setMenu((m) => !m);
                }}
              >
                <Icon name="more" size={18} />
              </button>
            </span>
          </div>
        </div>
        {menu && <ChatMenu chat={chat} onClose={() => setMenu(false)} onError={onError} />}
        {card && <ProfileCard chat={chat} at={card} onOpen={onOpen} onClose={() => setCard(null)} onError={onError} />}
      </div>
    </div>
  );
}

/** Trecho encontrado, com os termos destacados (marcadores \u0001 … \u0002 vindos do núcleo). */
export function Snippet({ text }: { text: string }) {
  const parts = text.split(/([\u0001][^\u0002]*[\u0002])/);
  return (
    <>
      {parts.map((p, i) =>
        p.startsWith("\u0001") ? (
          <mark key={i} className="rounded bg-accent-soft px-0.5 font-semibold text-text">
            {p.slice(1, -1)}
          </mark>
        ) : (
          <span key={i}>{p}</span>
        ),
      )}
    </>
  );
}

const SEARCH_KINDS: { id: SearchKind | null; label: string }[] = [
  { id: null, label: t("Tudo") },
  { id: "photos", label: t("Fotos") },
  { id: "videos", label: t("Vídeos") },
  { id: "documents", label: t("Documentos") },
  { id: "links", label: t("Links") },
  { id: "audio", label: t("Áudios") },
  { id: "starred", label: t("Favoritas") },
];

const DAY = 86_400_000;
const SEARCH_SINCE: { label: string; ms: number | null }[] = [
  { label: t("Qualquer data"), ms: null },
  { label: t("Últimas 24 horas"), ms: DAY },
  { label: t("Últimos 7 dias"), ms: 7 * DAY },
  { label: t("Últimos 30 dias"), ms: 30 * DAY },
  { label: t("Último ano"), ms: 365 * DAY },
];

const KIND_LABEL: Partial<Record<SearchHit["kind"], string>> = {
  image: t("Foto"),
  video: t("Vídeo"),
  document: t("Documento"),
  audio: t("Áudio"),
  voice_note: t("Mensagem de voz"),
};

function SearchResults({ chats, hits, starred, onOpen, onOpenJid }: { chats: ChatSummary[]; hits: SearchHit[] | null; starred: boolean; onOpen: (c: ChatSummary) => void; onOpenJid: (jid: string) => void }) {
  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-4">
      {chats.length > 0 && <h2 className="m-0 px-2.5 pb-1 pt-2 text-xs font-semibold uppercase tracking-wide text-muted">{t("Conversas")}</h2>}
      {chats.slice(0, 8).map((c) => (
        <button key={c.jid} type="button" className="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left hover:bg-surface-2" onClick={() => onOpen(c)}>
          <Avatar id={c.jid} name={c.title} size={40} group={c.kind === "group"} />
          <span className="truncate font-medium">{c.title}</span>
        </button>
      ))}
      <h2 className="m-0 px-2.5 pb-1 pt-3 text-xs font-semibold uppercase tracking-wide text-muted">{starred ? t("Mensagens favoritas") : t("Mensagens")}</h2>
      {hits == null && <p className="m-0 px-2.5 text-sm text-muted">{t("Buscando…")}</p>}
      {hits?.length === 0 && (
        <p className="m-0 px-2.5 text-sm text-muted">{starred ? t("Nenhuma mensagem favorita. Use “Favoritar” no menu de uma mensagem.") : t("Nenhuma mensagem encontrada.")}</p>
      )}
      {hits?.map((h) => (
        <button key={`${h.chat}-${h.id}-${h.from_me}`} type="button" className="flex w-full flex-col gap-0.5 rounded-xl px-2.5 py-2 text-left hover:bg-surface-2" onClick={() => {
          // Abre a conversa já na mensagem.
          requestJump({ chat: h.chat, id: h.id, ts: h.ts_ms });
          onOpenJid(h.chat);
        }}>
          <span className="flex items-baseline justify-between gap-2">
            <span className="truncate text-sm font-medium">{h.chat_title}</span>
            <span className="shrink-0 text-xs text-muted">{formatChatTime(h.ts_ms)}</span>
          </span>
          <span className="line-clamp-2 text-[13px] text-muted">
            {h.from_me && t("Você: ")}
            {h.snippet ? <Snippet text={h.snippet} /> : KIND_LABEL[h.kind] ?? t("Mensagem")}
          </span>
        </button>
      ))}
    </div>
  );
}

function NewChat({ onOpen, onClose }: { onOpen: (c: ChatSummary) => void; onClose: () => void }) {
  const [phone, setPhone] = useState("");
  const [dialog, setDialog] = useState<null | "group" | "join">(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function go(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      onOpen(await commands.startChatWithNumber(phone));
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
    <form className="mx-4 mb-2 flex flex-col gap-2 rounded-xl border border-border bg-surface-2 p-3" onSubmit={(e) => void go(e)}>
      <label htmlFor="new-chat-phone" className="text-sm font-medium">
        {t("Nova conversa por número")}
      </label>
      <div className="flex gap-2">
        <input
          id="new-chat-phone"
          type="tel"
          autoFocus
          placeholder="+55 11 99999-0000"
          className="min-w-0 flex-1 rounded-lg border border-border bg-surface px-3 py-1.5 text-sm outline-none focus:border-accent"
          value={phone}
          onChange={(e) => setPhone(e.target.value)}
        />
        <button type="submit" disabled={busy || phone.replace(/\D/g, "").length < 10} className="rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-on-accent hover:bg-accent-strong disabled:opacity-50">
          {busy ? t("Verificando…") : t("Conversar")}
        </button>
      </div>
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
      <p className="m-0 text-xs text-muted">{t("Com DDI e DDD. O Ponte Messenger confere se o número tem WhatsApp.")}</p>
      <div className="flex flex-wrap gap-2 border-t border-border pt-2">
        <button type="button" className="flex items-center gap-1.5 rounded-lg px-2 py-1 text-sm text-accent hover:bg-surface" onClick={() => setDialog("group")}>
          <Icon name="contacts" size={16} /> {t("Novo grupo")}
        </button>
        <button type="button" className="flex items-center gap-1.5 rounded-lg px-2 py-1 text-sm text-accent hover:bg-surface" onClick={() => setDialog("join")}>
          <Icon name="attach" size={16} /> {t("Entrar com link de convite")}
        </button>
      </div>
    </form>
    {dialog === "group" && <NewGroupDialog onClose={() => setDialog(null)} onCreated={(c) => (onOpen(c), onClose())} />}
    {dialog === "join" && <JoinGroupDialog onClose={() => setDialog(null)} onJoined={(c) => (onOpen(c), onClose())} />}
    </>
  );
}

/** Conversas por página da lista. */
const PAGE = 150;

export function ChatList({ selected, onOpen }: { selected: string | null; onOpen: (c: ChatSummary) => void }) {
  const [filter, setFilter] = useState<ChatFilter>("all");
  const [query, setQuery] = useState("");
  const [data, setData] = useState<Data | null>(null);
  // Os atalhos (Ctrl+Tab, Ctrl+E…) agem sobre o que a lista mostra.
  useEffect(() => setListedChats(data?.chats ?? []), [data]);
  // Lista na barra de tarefas (jump list): as conversas mais recentes da lista principal, sem arquivadas.
  const jumpKey = filter === "all" ? (data?.chats ?? []).filter((c) => !c.archived).slice(0, 6).map((c) => `${c.jid}${c.title}`).join("") : "";
  useEffect(() => {
    if (!jumpKey) return;
    const chats = jumpKey.split("").map((x) => {
      const [jid, title] = x.split("");
      return { jid: jid!, title: title ?? "" };
    });
    const timer = window.setTimeout(() => void commands.updateJumpList(chats).catch(() => {}), 1500);
    return () => window.clearTimeout(timer);
  }, [jumpKey]);
  const [error, setError] = useState<string | null>(null);
  // Conversas marcadas (0.1.14) e a última clicada, para o Shift+clique.
  const [picked, setPicked] = useState<Set<string>>(() => new Set());
  const anchor = useRef<string | null>(null);
  const pickRow = (e: React.MouseEvent, jid: string): boolean => {
    if (!(e.ctrlKey || e.metaKey || e.shiftKey || picked.size > 0)) return false;
    const order = data?.chats.map((c) => c.jid) ?? [];
    setPicked((cur) => pickChats(order, cur, anchor.current, jid, e.shiftKey));
    if (!e.shiftKey) anchor.current = jid;
    return true;
  };
  useEffect(() => {
    if (picked.size === 0) return;
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setPicked(new Set());
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [picked.size]);
  const [progress, setProgress] = useState<number | null>(null);
  const [newChat, setNewChat] = useState(false);
  const [hits, setHits] = useState<SearchHit[] | null>(null);
  // Filtros da busca: tipo, desde quando e uma conversa. Com um tipo escolhido, a busca funciona sem texto.
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [sKind, setSKind] = useState<SearchKind | null>(null);
  const [sSince, setSSince] = useState<number | null>(null);
  const [sChat, setSChat] = useState<string | null>(null);
  const filtered = sKind != null || sSince != null || sChat != null;
  const searching = query.trim().length >= 2 || (filtersOpen && sKind != null);
  const list = useRef<VirtuosoHandle>(null);

  // Setas (L08, acessibilidade): sobem e descem pela lista abrindo a conversa, a partir da busca ou da própria lista.
  const onArrows = (e: React.KeyboardEvent) => {
    if (searching || !data || (e.key !== "ArrowDown" && e.key !== "ArrowUp") || e.ctrlKey || e.altKey) return;
    const chats = data.chats;
    if (chats.length === 0) return;
    e.preventDefault();
    const at = chats.findIndex((c) => c.jid === selected);
    const next = arrowStep(chats.length, at, e.key === "ArrowDown" ? 1 : -1);
    const c = next == null ? undefined : chats[next];
    if (!c) return;
    if (next === chats.length - 1) more();
    onOpen(c);
    list.current?.scrollIntoView({ index: next ?? 0, behavior: "auto" });
  };

  // Busca nas mensagens (C30), com um pequeno atraso enquanto digita.
  useEffect(() => {
    if (!searching) {
      setHits(null);
      return;
    }
    setHits(null);
    const t = window.setTimeout(() => {
      const since = sSince == null ? null : Date.now() - sSince;
      commands
        .searchMessagesFiltered(query.trim(), { kind: sKind, chat: sChat, since_ms: since })
        .then((h) => setHits(h as SearchHit[]))
        .catch((e: unknown) => setError(errorText(e)));
    }, 200);
    return () => window.clearTimeout(t);
  }, [query, searching, sKind, sSince, sChat]);

  const openJid = (jid: string) =>
    void commands
      .openChat(jid)
      .then((c) => onOpen(c as ChatSummary))
      .catch((e: unknown) => setError(errorText(e)));

  // A lista vem aos pedaços: a primeira página e mais uma a cada vez que a rolagem chega ao fim.
  const [limit, setLimit] = useState(PAGE);
  // Listas personalizadas (B08): uma lista escolhida filtra a lista de conversas.
  const [lists, setLists] = useState<ChatListView[]>([]);
  const [chatList, setChatList] = useState<string | null>(null);
  const [newList, setNewList] = useState<string | null>(null);
  useEffect(() => setLimit(PAGE), [filter, query, chatList]);
  useEffect(() => {
    setPicked(new Set());
    anchor.current = null;
  }, [filter, query, chatList]);
  const load = useCallback(() => {
    commands
      .listChats(filter, query.trim() || null, limit, chatList)
      .then((d) => setData(d as Data))
      .catch((e: unknown) => setError(errorText(e)));
    void commands
      .chatLists()
      .then((l) => setLists(l as ChatListView[]))
      .catch(() => {});
  }, [filter, query, limit, chatList]);
  const more = () => {
    if (data && data.chats.length < data.total) setLimit((l) => l + PAGE);
  };

  useEffect(() => {
    load();
  }, [load]);

  useEffect(() => {
    const a = events.chatsChangedEvent.listen(() => load());
    const b = events.historySyncProgressEvent.listen((e) => {
      const p = (e.payload as { percent: number }).percent;
      setProgress(p >= 100 ? null : p);
    });
    return () => {
      void a.then((f) => f());
      void b.then((f) => f());
    };
  }, [load]);

  const archived = filter === "archived";
  // Conversas trancadas (B10): a pasta abre com o Windows Hello ou a senha do app e fecha ao sair dela.
  const locked = filter === "locked";
  const [unlocking, setUnlocking] = useState(false);
  const [password, setPassword] = useState("");
  const leave = () => {
    if (locked) void commands.closeLockedChats().catch(() => {});
    setFilter("all");
  };
  const openLocked = (pw: string | null) =>
    void commands
      .openLockedChats(pw)
      .then((ok) => {
        if (!ok) return setError(t("Não foi possível confirmar que é você."));
        setUnlocking(false);
        setPassword("");
        setChatList(null);
        setFilter("locked");
      })
      .catch((e: unknown) => setError(errorText(e)));
  return (
    <div className="flex h-full flex-col" onKeyDown={onArrows}>
      <header className="flex flex-col gap-3 px-4 pb-2 pt-5">
        {archived || locked ? (
          <button type="button" className="flex items-center gap-2 self-start text-xl font-semibold" onClick={leave}>
            <Icon name="back" size={20} />
            {archived ? t("Arquivadas") : t("Conversas trancadas")}
          </button>
        ) : (
          <div className="flex items-center justify-between">
            <h1 className="m-0 text-xl font-semibold">{t("Conversas")}</h1>
            <span className="flex items-center gap-1">
            <button
              type="button"
              aria-label={t("Mensagens favoritas")}
              title={t("Mensagens favoritas")}
              aria-pressed={filtersOpen && sKind === "starred"}
              className={`flex h-9 w-9 items-center justify-center rounded-xl ${filtersOpen && sKind === "starred" ? "bg-accent-soft text-accent" : "text-muted hover:bg-surface-2 hover:text-text"}`}
              onClick={() => {
                const on = filtersOpen && sKind === "starred";
                setFiltersOpen(!on);
                setSKind(on ? null : "starred");
              }}
            >
              <Icon name="star" size={19} />
            </button>
            <button
              type="button"
              aria-label={t("Nova conversa")}
              title={t("Nova conversa")}
              aria-expanded={newChat}
              className={`flex h-9 w-9 items-center justify-center rounded-xl ${newChat ? "bg-accent-soft text-accent" : "text-muted hover:bg-surface-2 hover:text-text"}`}
              onClick={() => setNewChat((v) => !v)}
            >
              <Icon name="plus" size={20} />
            </button>
            </span>
          </div>
        )}
        <label className="flex items-center gap-2 rounded-xl bg-surface-2 px-3 py-2 text-muted focus-within:ring-2 focus-within:ring-accent/40">
          <Icon name="search" size={17} />
          <input
            type="search"
            id="busca-conversas"
            placeholder={t("Pesquisar conversas e mensagens")}
            aria-label={t("Pesquisar conversas")}
            className="w-full bg-transparent text-sm text-text outline-none placeholder:text-muted"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <button
            type="button"
            aria-expanded={filtersOpen}
            className={`shrink-0 rounded-lg px-2 py-0.5 text-xs ${filtersOpen || filtered ? "bg-accent-soft font-medium text-accent" : "hover:bg-surface"}`}
            onClick={() => setFiltersOpen((v) => !v)}
          >
            {t("Filtros")}
          </button>
        </label>
        {filtersOpen && (
          <div className="flex flex-col gap-1.5 rounded-xl bg-surface-2 p-2 text-xs" aria-label={t("Filtros da busca")}>
            <div className="flex flex-wrap gap-1" role="radiogroup" aria-label={t("Tipo")}>
              {SEARCH_KINDS.map((k) => (
                <button
                  key={k.id ?? "all"}
                  type="button"
                  role="radio"
                  aria-checked={sKind === k.id}
                  className={`rounded-full px-2.5 py-1 ${sKind === k.id ? "bg-accent text-on-accent" : "bg-surface hover:bg-surface"}`}
                  onClick={() => setSKind(k.id)}
                >
                  {k.label}
                </button>
              ))}
            </div>
            <div className="flex gap-1.5">
              <select
                aria-label={t("Desde quando")}
                className="min-w-0 flex-1 rounded-lg border border-border bg-surface px-2 py-1"
                value={sSince ?? ""}
                onChange={(e) => setSSince(e.target.value ? Number(e.target.value) : null)}
              >
                {SEARCH_SINCE.map((o) => (
                  <option key={o.label} value={o.ms ?? ""}>
                    {o.label}
                  </option>
                ))}
              </select>
              <select
                aria-label={t("Conversa ou pessoa")}
                className="min-w-0 flex-1 rounded-lg border border-border bg-surface px-2 py-1"
                value={sChat ?? ""}
                onChange={(e) => setSChat(e.target.value || null)}
              >
                <option value="">{t("Todas as conversas")}</option>
                {(data?.chats ?? []).slice(0, 40).map((c) => (
                  <option key={c.jid} value={c.jid}>
                    {c.title}
                  </option>
                ))}
              </select>
            </div>
            {filtered && (
              <button
                type="button"
                className="self-start rounded px-1.5 py-0.5 text-muted hover:text-text"
                onClick={() => {
                  setSKind(null);
                  setSSince(null);
                  setSChat(null);
                }}
              >
                {t("Limpar filtros")}
              </button>
            )}
          </div>
        )}
        {!archived && !locked && (
          <div className="flex gap-1.5 overflow-x-auto" role="tablist">
            {FILTERS.map((f) => (
              <button
                key={f.id}
                type="button"
                role="tab"
                aria-selected={filter === f.id && chatList == null}
                className={`shrink-0 rounded-full px-3 py-1 text-[13px] transition-colors ${
                  filter === f.id && chatList == null ? "bg-accent font-medium text-on-accent" : "bg-surface-2 text-muted hover:text-text"
                }`}
                onClick={() => {
                  setChatList(null);
                  setFilter(f.id);
                }}
              >
                {f.label}
                {f.id === "unread" && data && data.unread_chats > 0 ? ` ${data.unread_chats}` : ""}
              </button>
            ))}
            {lists.map((l) => (
              <button
                key={l.id}
                type="button"
                role="tab"
                aria-selected={chatList === l.id}
                className={`shrink-0 rounded-full px-3 py-1 text-[13px] transition-colors ${
                  chatList === l.id ? "bg-accent font-medium text-on-accent" : "bg-surface-2 text-muted hover:text-text"
                }`}
                onClick={() => {
                  setFilter("all");
                  setChatList(l.id);
                }}
              >
                {l.color != null && <span aria-hidden className="mr-1.5 inline-block h-2 w-2 rounded-full align-middle" style={{ background: labelColor(l.color) }} />}
                {l.name}
              </button>
            ))}
            <button
              type="button"
              aria-label={t("Nova lista")}
              title={t("Nova lista")}
              className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-surface-2 text-muted hover:text-text"
              onClick={() => setNewList("")}
            >
              <Icon name="plus" size={14} />
            </button>
          </div>
        )}
        {newList != null && (
          <form
            className="flex items-center gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              void commands
                .createChatList(newList)
                .then((id) => {
                  setNewList(null);
                  setFilter("all");
                  setChatList(id);
                })
                .catch((err: unknown) => setError(errorText(err)));
            }}
          >
            <input
              autoFocus
              maxLength={40}
              aria-label={t("Nome da lista")}
              placeholder={t("Nome da lista (ex.: Família)")}
              className="min-w-0 flex-1 rounded-lg border border-border bg-surface-2 px-3 py-1.5 text-sm outline-none focus:border-accent"
              value={newList}
              onChange={(e) => setNewList(e.target.value)}
              onKeyDown={(e) => e.key === "Escape" && setNewList(null)}
            />
            <button type="submit" disabled={!newList.trim()} className="rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-on-accent disabled:opacity-50">
              {t("Criar")}
            </button>
          </form>
        )}
        {chatList != null && lists.find((l) => l.id === chatList)?.business && (
          <div className="text-xs text-muted">{t("Etiqueta comercial: ponha ou tire conversas pelo menu de cada uma; crie e apague etiquetas no celular.")}</div>
        )}
        {chatList != null && !lists.find((l) => l.id === chatList)?.business && (
          <div className="flex items-center justify-between text-xs text-muted">
            <span>{t("Adicione conversas pelo menu de cada uma (⋮ → Listas).")}</span>
            <button
              type="button"
              className="rounded px-1.5 py-0.5 text-danger hover:bg-surface-2"
              onClick={() => {
                const id = chatList;
                setChatList(null);
                void commands.deleteChatList(id).catch((err: unknown) => setError(errorText(err)));
              }}
            >
              {t("Apagar lista")}
            </button>
          </div>
        )}
        {progress != null && (
          <div className="text-xs text-muted" aria-live="polite">
            {t("Sincronizando o histórico…")} {progress}%
            <div className="mt-1 h-1 overflow-hidden rounded-full bg-surface-2">
              <div className="h-1 rounded-full bg-accent transition-[width]" style={{ width: `${progress}%` }} />
            </div>
          </div>
        )}
      </header>
      {newChat && <NewChat onOpen={onOpen} onClose={() => setNewChat(false)} />}
      {searching && <SearchResults chats={data?.chats ?? []} hits={hits} starred={sKind === "starred"} onOpen={onOpen} onOpenJid={openJid} />}
      {!searching && !archived && !locked && data && data.locked_count > 0 && (
        <div className="px-2">
          {!unlocking ? (
            <button type="button" className="flex w-full items-center gap-3 rounded-xl px-2.5 py-2.5 text-left text-sm hover:bg-surface-2" onClick={() => setUnlocking(true)}>
              <span className="flex h-12 w-12 items-center justify-center text-accent">
                <Icon name="lock" size={22} />
              </span>
              <span className="flex-1 font-medium">{t("Conversas trancadas")}</span>
              <span className="text-xs text-muted">{data.locked_count}</span>
            </button>
          ) : (
            <form
              className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm"
              onSubmit={(e) => {
                e.preventDefault();
                openLocked(password || null);
              }}
            >
              <span className="font-medium">{t("Confirme que é você")}</span>
              <button type="button" className="self-start rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent" onClick={() => openLocked(null)}>
                {t("Usar o Windows Hello")}
              </button>
              <input
                type="password"
                aria-label={t("Senha do app")}
                placeholder={t("ou a senha do app")}
                className="rounded-lg border border-border bg-surface px-3 py-1.5 outline-none focus:border-accent"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />
              <div className="flex justify-end gap-2">
                <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface" onClick={() => (setUnlocking(false), setPassword(""))}>
                  {t("Cancelar")}
                </button>
                <button type="submit" disabled={!password} className="rounded-lg px-3 py-1.5 font-medium text-accent hover:bg-surface disabled:opacity-50">
                  {t("Abrir")}
                </button>
              </div>
            </form>
          )}
        </div>
      )}
      {!searching && !archived && !locked && data && data.archived_count > 0 && (
        <div className="px-2">
          <button
            type="button"
            className="flex w-full items-center gap-3 rounded-xl px-2.5 py-2.5 text-left text-sm hover:bg-surface-2"
            onClick={() => setFilter("archived")}
          >
            <span className="flex h-12 w-12 items-center justify-center text-accent">
              <Icon name="archive" size={22} />
            </span>
            <span className="flex-1 font-medium">{t("Arquivadas")}</span>
            <span className="text-xs text-muted">{data.archived_count}</span>
          </button>
        </div>
      )}
      {error && <p className="px-4 text-sm text-danger">{error}</p>}
      {picked.size > 0 && data && (
        <PickBar
          chats={data.chats.filter((c) => picked.has(c.jid))}
          onDone={() => setPicked(new Set())}
          onError={setError}
        />
      )}
      {!searching && data && data.chats.length === 0 && (
        <p className="px-6 py-10 text-center text-sm text-muted">
          {query ? t("Nenhuma conversa encontrada.") : archived ? t("Nenhuma conversa arquivada.") : locked ? t("Nenhuma conversa trancada.") : t("Suas conversas aparecem aqui depois da sincronização.")}
        </p>
      )}
      {!searching && data && data.chats.length > 0 && (
        <Virtuoso
          ref={list}
          className="flex-1"
          tabIndex={0}
          aria-label={t("Lista de conversas (setas para navegar)")}
          data={data.chats}
          computeItemKey={(_, c) => c.jid}
          endReached={more}
          itemContent={(_, c) => <Row chat={c} selected={c.jid === selected} picked={picked.has(c.jid)} onOpen={() => onOpen(c)} onPick={(e) => pickRow(e, c.jid)} onError={setError} />}
        />
      )}
    </div>
  );
}
