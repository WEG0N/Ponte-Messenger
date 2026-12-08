// Conversa (Fase 5): histórico, envio de texto, estado de entrega, "digitando…" e confirmação de leitura ao abrir.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ScheduledBar } from "./ScheduleDialog";
import { ChatSearch } from "./ChatSearch";
import { useWallpaperImage } from "../../lib/wallpaper";
import { onInfoRequest, takeInfoRequest } from "../../lib/infoRequest";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import { commands, events, type ChatSummary, type GroupView, type MessageView, type PinnedView, type SearchHit, type UnreadMention } from "../../lib/ipc/bindings";
import { memberSummary, sendBlockedReason } from "../../lib/group";
import { GroupPanel } from "../groups/GroupPanel";
import { ContactPanel } from "./ContactPanel";
import { formatDayLabel, formatMessageTime, sameDay } from "../../lib/format";
import { activityLabel, useActivity } from "../../lib/activity";
import { Icon } from "../../ui/Icon";
import { Avatar } from "./Avatar";
import { Bubble } from "./Bubble";
import { Composer } from "./Composer";
import { ForwardDialog } from "./ForwardDialog";
import { canForwardAll, copyText, inOrder, starTarget } from "../../lib/selection";
import { albumRuns } from "../../lib/albums";
import { usePreferences } from "../../lib/prefs";
import { timerLabel, useChatTimer } from "./ChatTimer";
import { errorText, plural, t } from "../../lib/i18n";
import { hideKey, later, useHidden } from "../../lib/undo";
import { firstUnread, onJumpRequest, takeJump } from "../../lib/unread";
import { saveSpot, spotFor } from "../../lib/resume";
import { nextVoiceAfter, setNextVoice } from "../../lib/voicePlayer";

const PAGE = 60;

/** A janela está visível e em foco: só então a leitura é confirmada (como no app oficial). */
function windowActive() {
  return document.visibilityState === "visible" && document.hasFocus();
}

/** Resposta em particular (C04) a caminho: a mensagem do grupo `from` que a conversa nova deve citar. */
export type PrivateReply = { from: string; msg: MessageView };

export function Conversation({
  chat,
  onOpenChat,
  onReplyPrivately,
  privateReply = null,
}: {
  chat: ChatSummary;
  onOpenChat?: (jid: string) => void;
  onReplyPrivately?: (to: string, reply: PrivateReply) => void;
  /** Abrir já respondendo em particular a esta mensagem de grupo. */
  privateReply?: PrivateReply | null;
}) {
  const isGroup = chat.kind === "group";
  const [group, setGroup] = useState<GroupView | null>(null);
  // Painel de dados: aberto pelo topo da conversa ou pelo cartão de perfil da lista ("Dados").
  const [panel, setPanel] = useState(() => takeInfoRequest(chat.jid));
  useEffect(() => onInfoRequest(chat.jid, () => setPanel(true)), [chat.jid]);
  const direct = chat.jid.endsWith("@s.whatsapp.net");
  // Nesta janela separada da conversa, o botão de abrir em outra janela não faz sentido.
  const inPopout = location.hash.startsWith("#chat=");
  const timer = timerLabel(useChatTimer(chat.jid));

  // Dados do grupo (Fase 8): buscados no servidor ao abrir quando estão velhos; depois, lidos do banco local.
  useEffect(() => {
    if (!isGroup) return;
    setGroup(null);
    let alive = true;
    const load = () =>
      commands
        .groupInfo(chat.jid, false)
        .then((g) => alive && setGroup((g as GroupView | null) ?? null))
        .catch(() => {});
    load();
    const un = events.chatsChangedEvent.listen(() => load());
    return () => {
      alive = false;
      void un.then((f) => f());
    };
  }, [chat.jid, isGroup]);

  const [msgs, setMsgs] = useState<MessageView[]>([]);
  const albums = useMemo(() => albumRuns(msgs), [msgs]);
  const [prefs] = usePreferences();
  const wallImage = useWallpaperImage();
  const [hasMore, setHasMore] = useState(true);
  // Histórico antigo (C31): o pedido ao celular vale uma vez por abertura da conversa.
  const [olderAsked, setOlderAsked] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [firstIndex, setFirstIndex] = useState(1_000_000);
  const list = useRef<VirtuosoHandle>(null);
  const lastMarked = useRef(0);
  // Divisória "N mensagens não lidas" (rodada 0.1.12): calculada uma vez, na primeira página, com a contagem de
  // quando a conversa abriu (ela zera logo em seguida, ao confirmar a leitura).
  const unreadAtOpen = useRef(chat.unread);
  const markedAtOpen = useRef(chat.marked_unread);
  const dividerDone = useRef(false);
  const [divider, setDivider] = useState<{ id: string; n: number } | null>(null);
  const [seenDivider, setSeenDivider] = useState(false);
  const [range, setRange] = useState<{ startIndex: number; endIndex: number } | null>(null);
  const [atBottom, setAtBottom] = useState(true);
  const hidden = useHidden();
  const activity = useActivity(chat.jid);
  const [replyTo, setReplyTo] = useState<MessageView | null>(privateReply?.msg ?? null);
  const [replyChat, setReplyChat] = useState<string | null>(privateReply?.from ?? null);

  // Conversa aberta: sem aviso do Windows para ela enquanto a janela estiver em foco.
  useEffect(() => {
    void commands.setActiveChat(chat.jid).catch(() => {});
    return () => void commands.setActiveChat(null).catch(() => {});
  }, [chat.jid]);
  const [editing, setEditing] = useState<MessageView | null>(null);

  // Seleção múltipla (C22): marcar várias para copiar, favoritar, encaminhar ou apagar de uma vez.
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [bulkForward, setBulkForward] = useState(false);
  const [bulkDelete, setBulkDelete] = useState(false);
  const selecting = selected.size > 0;
  const toggleSelect = (m: MessageView) =>
    setSelected((s) => {
      const n = new Set(s);
      if (n.has(m.id)) n.delete(m.id);
      else n.add(m.id);
      return n;
    });
  useEffect(() => setSelected(new Set()), [chat.jid]);
  useEffect(() => {
    if (!selecting) return;
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !bulkForward && setSelected(new Set());
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [selecting, bulkForward]);
  async function bulk(action: (id: string) => Promise<unknown>) {
    const ids = inOrder(msgs, selected).map((m) => m.id);
    try {
      for (const id of ids) await action(id);
      setSelected(new Set());
    } catch (e) {
      setError(errorText(e));
    }
  }

  // Mensagens fixadas (C11): a faixa no topo mostra uma por vez; clicar pula até ela e passa para a próxima.
  const [pinned, setPinned] = useState<PinnedView[]>([]);
  const [pinIdx, setPinIdx] = useState(0);
  useEffect(() => {
    setPinned([]);
    setPinIdx(0);
    const load = () =>
      void commands
        .pinnedMessages(chat.jid)
        .then(setPinned)
        .catch(() => {});
    load();
    const un = events.chatsChangedEvent.listen(() => load());
    return () => {
      void un.then((f) => f());
    };
  }, [chat.jid]);
  const pinnedIds = new Set(pinned.map((p) => p.id));
  const shownPin = pinned.length > 0 ? pinned[pinIdx % pinned.length] : undefined;

  // Pular até uma mensagem (C03, C11, C29) ou uma data: carrega páginas mais antigas até chegar, rola e destaca.
  const [flash, setFlash] = useState<string | null>(null);
  const [searching, setSearching] = useState(false);
  useEffect(() => setSearching(false), [chat.jid]);

  /** Carrega páginas mais antigas enquanto `keepGoing` pedir (no máximo `pages` páginas de `size`). */
  async function loadOlderUntil(keepGoing: (all: MessageView[]) => boolean, size: number, pages: number): Promise<MessageView[]> {
    let all = msgs;
    let more = hasMore;
    let added = 0;
    for (let i = 0; i < pages && more && all.length > 0 && keepGoing(all); i++) {
      const older = (await commands.chatMessages(chat.jid, all[0]!.ts_ms, size)) as MessageView[];
      more = older.length === size;
      added += older.length;
      all = [...older, ...all];
    }
    if (added > 0) {
      setHasMore(more);
      setFirstIndex((f) => f - added);
      setMsgs(all);
    }
    return all;
  }

  function showAt(idx: number, id: string, align: "center" | "start") {
    // Depois de a lista receber as páginas novas.
    requestAnimationFrame(() => list.current?.scrollToIndex({ index: idx, align, behavior: "smooth" }));
    setFlash(id);
    window.setTimeout(() => setFlash((f) => (f === id ? null : f)), 2000);
  }

  /** Com o horário (`ts`) da mensagem, carrega de uma vez até ele, em páginas grandes; sem, procura página a página. */
  async function jumpTo(id: string, ts?: number | null) {
    const all =
      ts != null
        ? await loadOlderUntil((a) => (a[0]!.ts_ms ?? 0) >= ts && !a.some((x) => x.id === id), 500, 400)
        : await loadOlderUntil((a) => !a.some((x) => x.id === id), PAGE, 20);
    const idx = all.findIndex((x) => x.id === id);
    if (idx < 0) {
      setError(t("A mensagem não está mais nesta conversa."));
      return;
    }
    showAt(idx, id, "center");
  }

  /** Voltar onde parou (0.1.14): como `jumpTo`, mas sem destacar a mensagem e com ela no alto da tela. */
  async function resumeAt(id: string, ts: number | null) {
    const all =
      ts != null
        ? await loadOlderUntil((a) => (a[0]!.ts_ms ?? 0) >= ts && !a.some((x) => x.id === id), 500, 40)
        : await loadOlderUntil((a) => !a.some((x) => x.id === id), PAGE, 5);
    const idx = all.findIndex((x) => x.id === id);
    if (idx >= 0) requestAnimationFrame(() => list.current?.scrollToIndex({ index: idx, align: "start" }));
  }

  /** Ir para uma data: a primeira mensagem a partir de `ms` (ou a última, se a data é depois de todas). */
  async function jumpToTime(ms: number) {
    const all = await loadOlderUntil((a) => (a[0]!.ts_ms ?? 0) >= ms, 500, 400);
    if (all.length === 0) return;
    let idx = all.findIndex((x) => (x.ts_ms ?? 0) >= ms);
    if (idx < 0) idx = all.length - 1;
    // A conversa neste computador começa depois do dia escolhido: vai para a primeira e avisa.
    if (idx === 0 && (all[0]!.ts_ms ?? 0) > ms + 86_400_000) {
      setError(t("Não há mensagens tão antigas neste computador."));
    }
    showAt(idx, all[idx]!.id, "start");
  }

  const loadLatest = useCallback(() => {
    commands
      .chatMessages(chat.jid, null, PAGE)
      .then((m) => {
        const page = m as MessageView[];
        if (!dividerDone.current) {
          dividerDone.current = true;
          const first = firstUnread(page, unreadAtOpen.current);
          setDivider(first ? { id: first, n: unreadAtOpen.current } : null);
        }
        // Página incompleta = não há mais nada antes: substitui tudo (inclusive depois de "limpar conversa").
        // Página cheia: mantém as mais antigas já carregadas pela rolagem e troca só a parte mais nova.
        setMsgs((old) => {
          if (page.length < PAGE) return page;
          const oldestNew = page[0]?.ts_ms ?? 0;
          return [...old.filter((x) => (x.ts_ms ?? 0) < oldestNew), ...page];
        });
        setHasMore((h) => h && page.length === PAGE);
      })
      .catch((e: unknown) => setError(errorText(e)));
  }, [chat.jid]);

  useEffect(() => {
    setMsgs([]);
    setHasMore(true);
    setFirstIndex(1_000_000);
    lastMarked.current = 0;
    loadLatest();
    const un = events.chatsChangedEvent.listen(() => loadLatest());
    return () => {
      void un.then((f) => f());
    };
  }, [loadLatest]);

  // Confirmação de leitura (B05, C13): ao abrir, quando chega mensagem nova com a janela em foco, e ao voltar
  // o foco para a janela.
  const markRead = useCallback(() => {
    const newestIncoming = msgs.reduce((t, m) => (!m.from_me && (m.ts_ms ?? 0) > t ? (m.ts_ms ?? 0) : t), 0);
    const pending = newestIncoming > lastMarked.current || (lastMarked.current === 0 && (chat.unread > 0 || chat.marked_unread));
    if (!pending || !windowActive()) return;
    lastMarked.current = Math.max(newestIncoming, 1);
    void commands.markChatRead(chat.jid).catch((e: unknown) => setError(errorText(e)));
  }, [msgs, chat.jid, chat.unread, chat.marked_unread]);

  // Mensagens de voz seguidas tocam em sequência (0.1.14): a conversa aberta diz qual vem depois.
  const msgsRef = useRef(msgs);
  msgsRef.current = msgs;
  useEffect(
    () =>
      setNextVoice(async (done) => {
        if (done.chat !== chat.jid) return null;
        const n = nextVoiceAfter(msgsRef.current, done.id);
        if (!n) return null;
        const url = await commands.mediaUrl(chat.jid, n.id);
        return { chat: chat.jid, id: n.id, url, title: n.sender_name ?? chat.title, fromMe: false, sender: n.sender ?? null, voice: true };
      }),
    [chat.jid, chat.title],
  );

  useEffect(() => {
    markRead();
    window.addEventListener("focus", markRead);
    return () => window.removeEventListener("focus", markRead);
  }, [markRead]);

  // Pedido de mostrar uma mensagem vindo da busca global ou das favoritas: ao abrir e com a conversa já aberta.
  const jumpRef = useRef(jumpTo);
  jumpRef.current = jumpTo;
  const resumeRef = useRef(resumeAt);
  resumeRef.current = resumeAt;
  const loaded = msgs.length > 0;
  useEffect(() => {
    if (!loaded) return;
    const go = () => {
      const j = takeJump(chat.jid);
      if (j) void jumpRef.current(j.id, j.ts);
      return !!j;
    };
    // Sem pedido de salto nem mensagem nova: volta para onde a leitura parou.
    if (!go() && unreadAtOpen.current === 0 && !markedAtOpen.current) {
      const s = spotFor(chat.jid);
      if (s) void resumeRef.current(s.id, s.ts);
    }
    return onJumpRequest(() => void go());
  }, [loaded, chat.jid]);

  // Guarda onde a leitura está: a primeira mensagem visível, ou nada quando está no fim. Gravado ao sair.
  const spot = useRef<{ id: string; ts: number | null } | null>(null);
  useEffect(() => {
    if (!range || msgs.length === 0) return;
    const top = msgs[range.startIndex - firstIndex];
    spot.current = atBottom || !top ? null : { id: top.id, ts: top.ts_ms };
  }, [range, atBottom, msgs, firstIndex]);
  useEffect(() => {
    const jid = chat.jid;
    const flush = () => saveSpot(jid, spot.current);
    window.addEventListener("beforeunload", flush);
    return () => {
      window.removeEventListener("beforeunload", flush);
      flush();
    };
  }, [chat.jid]);

  // Menções a você ainda não lidas (0.1.14): o botão "@" pula de uma em uma.
  const [mentions, setMentions] = useState<UnreadMention[]>([]);
  useEffect(() => {
    setMentions([]);
    if (!isGroup || unreadAtOpen.current === 0) return;
    void commands
      .unreadMentions(chat.jid, unreadAtOpen.current)
      .then(setMentions)
      .catch(() => {});
  }, [chat.jid, isGroup]);
  // Menção que apareceu na tela já foi vista.
  useEffect(() => {
    if (!range || mentions.length === 0) return;
    const seen = new Set<string>();
    for (let i = range.startIndex; i <= range.endIndex; i++) {
      const m = msgs[i - firstIndex];
      if (m) seen.add(m.id);
    }
    if (mentions.some((x) => seen.has(x.id))) setMentions((l) => l.filter((x) => !seen.has(x.id)));
  }, [range, mentions, msgs, firstIndex]);

  const dividerIdx = divider ? msgs.findIndex((x) => x.id === divider.id) : -1;
  // A divisória apareceu na tela: o botão "não lidas" some.
  useEffect(() => {
    if (dividerIdx >= 0 && range && firstIndex + dividerIdx >= range.startIndex && firstIndex + dividerIdx <= range.endIndex) setSeenDivider(true);
  }, [dividerIdx, range, firstIndex]);
  const showUnreadJump = divider != null && dividerIdx >= 0 && !seenDivider && range != null && firstIndex + dividerIdx < range.startIndex;

  async function loadOlder() {
    if (!hasMore || msgs.length === 0) return;
    const older = (await commands.chatMessages(chat.jid, msgs[0]!.ts_ms, PAGE)) as MessageView[];
    setHasMore(older.length === PAGE);
    setFirstIndex((i) => i - older.length);
    setMsgs((m) => [...older, ...m]);
  }

  return (
    <div className="flex h-full">
    <div
      className="anim-chat flex h-full min-w-0 flex-1 flex-col bg-chat"
      data-wallpaper={prefs.wallpaper === "custom" && !wallImage ? "default" : prefs.wallpaper}
      style={prefs.wallpaper === "custom" && wallImage ? { backgroundImage: `url(${wallImage})` } : undefined}
    >
      <header className="flex h-16 shrink-0 items-center border-b border-border bg-surface px-3">
        <button
          type="button"
          className={`flex min-w-0 flex-1 items-center gap-3 rounded-xl px-2 py-1.5 text-left ${isGroup || direct ? "hover:bg-surface-2" : "cursor-default"}`}
          onClick={() => (isGroup || direct) && setPanel((p) => !p)}
          title={isGroup ? t("Dados do grupo") : direct ? t("Dados do contato") : undefined}
          disabled={!(isGroup || direct)}
        >
          <Avatar id={chat.jid} name={chat.title} size={40} group={isGroup} />
          <div className="min-w-0">
            <h2 className="m-0 truncate text-base font-semibold">{chat.title}</h2>
            <p className={`m-0 truncate text-xs ${activity ? "font-medium text-accent" : "text-muted"}`}>
              {activity ? activityLabel(activity) : isGroup ? memberSummary(group) : t("Conversa")}
              {!activity && timer && <span title={t("Mensagens temporárias")}> · ⏱ {timer}</span>}
            </p>
          </div>
        </button>
        <button
          type="button"
          aria-label={t("Buscar nesta conversa")}
          title={t("Buscar nesta conversa ou ir para uma data")}
          aria-pressed={searching}
          className={`flex h-10 w-10 shrink-0 items-center justify-center rounded-full hover:bg-surface-2 hover:text-text ${searching ? "text-accent" : "text-muted"}`}
          onClick={() => setSearching((v) => !v)}
        >
          <Icon name="search" size={19} />
        </button>
        {!inPopout && (
          <button
            type="button"
            aria-label={t("Abrir em outra janela")}
            title={t("Abrir em outra janela")}
            className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
            onClick={() => void commands.openChatWindow(chat.jid, chat.title).catch((e: unknown) => setError(errorText(e)))}
          >
            <Icon name="popout" size={19} />
          </button>
        )}
        {chat.kind === "direct" && chat.jid.endsWith("@s.whatsapp.net") && (
          <button
            type="button"
            aria-label={t("Ligar para {0}", { 0: chat.title })}
            title={t("Chamada de voz")}
            className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
            onClick={() => void commands.startCall(chat.jid, false).catch((e: unknown) => setError(errorText(e)))}
          >
            <Icon name="phone" size={20} />
          </button>
        )}
        {isGroup && group?.my_role != null && (
          <>
            <button
              type="button"
              aria-label={t("Chamada de vídeo em grupo com {0}", { 0: chat.title })}
              title={t("Chamada de vídeo em grupo")}
              className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
              onClick={() => void commands.startGroupCall(chat.jid, true).catch((e: unknown) => setError(errorText(e)))}
            >
              <Icon name="video" size={20} />
            </button>
            <button
              type="button"
              aria-label={t("Chamada de voz em grupo com {0}", { 0: chat.title })}
              title={t("Chamada de voz em grupo")}
              className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
              onClick={() => void commands.startGroupCall(chat.jid, false).catch((e: unknown) => setError(errorText(e)))}
            >
              <Icon name="phone" size={20} />
            </button>
          </>
        )}
        {chat.kind === "direct" && chat.jid.endsWith("@s.whatsapp.net") && (
          <button
            type="button"
            aria-label={t("Chamada de vídeo com {0}", { 0: chat.title })}
            title={t("Chamada de vídeo")}
            className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
            onClick={() => void commands.startCall(chat.jid, true).catch((e: unknown) => setError(errorText(e)))}
          >
            <Icon name="video" size={20} />
          </button>
        )}
      </header>
      {searching && (
        <ChatSearch
          jid={chat.jid}
          onJump={(h: SearchHit) => void jumpTo(h.id, h.ts_ms)}
          onDate={(ms) => void jumpToTime(ms)}
          onClose={() => setSearching(false)}
        />
      )}
      {shownPin && (
        <button
          type="button"
          className="flex shrink-0 items-center gap-3 border-b border-border bg-surface px-5 py-2 text-left text-sm hover:bg-surface-2"
          title={t("Ir para a mensagem fixada")}
          onClick={() => {
            void jumpTo(shownPin.id);
            setPinIdx((i) => i + 1);
          }}
        >
          <Icon name="pin" size={16} className="shrink-0 text-muted" />
          <span className="min-w-0 flex-1">
            <span className="block text-xs font-medium text-accent">
              {pinned.length > 1 ? t("Mensagem fixada {0} de {1}", { 0: (pinIdx % pinned.length) + 1, 1: pinned.length }) : t("Mensagem fixada")}
              {" · "}
              {shownPin.from_me ? t("Você") : (shownPin.sender_name ?? chat.title)}
            </span>
            <span className="block truncate">{shownPin.preview ?? t("Mensagem")}</span>
          </span>
        </button>
      )}
      {error && (
        <p className="m-0 px-4 py-1 text-sm text-danger" role="alert">
          {error}
        </p>
      )}
      {msgs.length === 0 && !error ? (
        <div className="flex flex-1 items-center justify-center p-6">
          <p className="m-0 rounded-full bg-surface px-4 py-2 text-sm text-muted">{t("Nenhuma mensagem nesta conversa ainda.")}</p>
        </div>
      ) : (
        <Virtuoso
          ref={list}
          className="flex-1"
          data={msgs}
          firstItemIndex={firstIndex}
          initialTopMostItemIndex={dividerIdx > 0 ? { index: dividerIdx, align: "start" } : Math.max(0, msgs.length - 1)}
          rangeChanged={setRange}
          atBottomStateChange={setAtBottom}
          startReached={() => void loadOlder()}
          components={{
            Header: () =>
              !hasMore && msgs.length > 0 ? (
                <div className="flex flex-col items-center gap-1 py-3 text-xs text-muted">
                  <button
                    type="button"
                    disabled={olderAsked}
                    className="rounded-full bg-surface px-3 py-1.5 font-medium text-accent shadow-[0_1px_1px_rgb(0_0_0/0.05)] hover:bg-surface-2 disabled:opacity-60"
                    onClick={() => {
                      setOlderAsked(true);
                      void commands.requestOlderHistory(chat.jid).catch((e: unknown) => {
                        setOlderAsked(false);
                        setError(errorText(e));
                      });
                    }}
                  >
                    {t("Carregar mensagens mais antigas do celular")}
                  </button>
                  {olderAsked && <span>{t("Pedido enviado. O celular precisa estar ligado e conectado.")}</span>}
                </div>
              ) : null,
          }}
          followOutput="smooth"
          computeItemKey={(_, m) => `${m.id}-${m.from_me}`}
          itemContent={(i, m) => {
            const idx = i - firstIndex;
            const prev = idx > 0 ? msgs[idx - 1] : undefined;
            const showDay = !prev || !sameDay(prev.ts_ms, m.ts_ms);
            // Álbum (D02): o primeiro item mostra a grade; os seguintes ficam dentro dela.
            const slot = albums.get(idx);
            if (slot && "hidden" in slot) return <div className="h-px" />;
            // Apagada para mim, esperando o Desfazer.
            if (hidden.has(hideKey(chat.jid, m.id))) return <div className="h-px" />;
            return (
              <div className={`px-[6%] ${prev && prev.from_me === m.from_me && !showDay ? "pt-0.5" : "pt-2"}`}>
                {showDay && (
                  <div className="my-3 flex justify-center">
                    <span className="rounded-lg bg-surface px-3 py-1 text-xs font-medium text-muted shadow-[0_1px_1px_rgb(0_0_0/0.05)]">
                      {formatDayLabel(m.ts_ms)}
                    </span>
                  </div>
                )}
                {divider?.id === m.id && (
                  <div className="my-3 flex justify-center" role="separator">
                    <span className="rounded-lg bg-accent-soft px-3 py-1 text-xs font-medium text-accent shadow-[0_1px_1px_rgb(0_0_0/0.05)]">
                      {plural(divider.n, "{n} mensagem não lida", "{n} mensagens não lidas")}
                    </span>
                  </div>
                )}
                <Bubble
                  m={m}
                  chat={chat.jid}
                  pinned={pinnedIds.has(m.id)}
                  highlight={flash === m.id}
                  onJump={(id) => void jumpTo(id)}
                  group={isGroup}
                  groupAdmin={group?.i_am_admin ?? false}
                  onError={setError}
                  onReply={(x) => {
                    setEditing(null);
                    setReplyChat(null);
                    setReplyTo(x);
                  }}
                  onReplyPrivately={(x) => x.sender && onReplyPrivately?.(x.sender, { from: chat.jid, msg: x })}
                  onOpenChat={onOpenChat}
                  selecting={selecting}
                  selected={selected.has(m.id)}
                  onToggleSelect={toggleSelect}
                  album={slot && "members" in slot ? slot.members : undefined}
                  onEdit={(x) => {
                    setReplyTo(null);
                    setEditing(x);
                  }}
                />
              </div>
            );
          }}
        />
      )}
      {(showUnreadJump || (!atBottom && msgs.length > 0) || mentions.length > 0) && (
        <div className="pointer-events-none relative h-0">
          {mentions.length > 0 && (
            <button
              type="button"
              aria-label={plural(mentions.length, "{n} menção a você", "{n} menções a você")}
              title={plural(mentions.length, "{n} menção a você", "{n} menções a você")}
              className={`pointer-events-auto absolute right-5 flex h-10 w-10 items-center justify-center rounded-full bg-surface text-accent shadow-md hover:bg-surface-2 ${!atBottom && msgs.length > 0 ? "bottom-16" : "bottom-3"}`}
              onClick={() => {
                const [next, ...rest] = mentions;
                if (!next) return;
                setMentions(rest);
                void jumpTo(next.id, next.ts_ms);
              }}
            >
              <Icon name="at" size={20} />
              <span className="absolute -right-1 -top-1 min-w-[18px] rounded-full bg-accent px-1 text-center text-[11px] font-semibold leading-[18px] text-on-accent">
                {mentions.length}
              </span>
            </button>
          )}
          {showUnreadJump && divider && (
            <button
              type="button"
              className="pointer-events-auto absolute bottom-3 left-1/2 flex -translate-x-1/2 items-center gap-1.5 rounded-full bg-surface px-3 py-1.5 text-xs font-medium text-accent shadow-md hover:bg-surface-2"
              onClick={() => {
                setSeenDivider(true);
                list.current?.scrollToIndex({ index: dividerIdx, align: "start", behavior: "smooth" });
              }}
            >
              <span aria-hidden>↑</span>
              {plural(divider.n, "{n} não lida", "{n} não lidas")}
            </button>
          )}
          {!atBottom && msgs.length > 0 && (
            <button
              type="button"
              aria-label={t("Ir para as mais recentes")}
              title={t("Ir para as mais recentes")}
              className="pointer-events-auto absolute bottom-3 right-5 flex h-10 w-10 items-center justify-center rounded-full bg-surface text-muted shadow-md hover:text-text"
              onClick={() => list.current?.scrollToIndex({ index: msgs.length - 1, align: "end", behavior: "smooth" })}
            >
              <span aria-hidden className="text-lg leading-none">↓</span>
            </button>
          )}
        </div>
      )}
      {selecting ? (
        <footer className="flex shrink-0 items-center gap-2 bg-surface px-4 py-3 text-sm">
          <button type="button" aria-label={t("Cancelar seleção")} className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2" onClick={() => setSelected(new Set())}>
            <Icon name="close" size={18} />
          </button>
          <span className="flex-1 font-medium">{plural(selected.size, "{n} selecionada", "{n} selecionadas")}</span>
          <button
            type="button"
            title={t("Copiar")}
            aria-label={t("Copiar")}
            className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
            onClick={() =>
              void navigator.clipboard
                .writeText(copyText(inOrder(msgs, selected), chat.title))
                .then(() => setSelected(new Set()))
                .catch((e: unknown) => setError(errorText(e)))
            }
          >
            <Icon name="copy" size={18} />
          </button>
          <button
            type="button"
            title={t("Favoritar")}
            aria-label={t("Favoritar")}
            className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
            onClick={() => {
              const starred = starTarget(inOrder(msgs, selected));
              void bulk((id) => commands.messageAction(chat.jid, id, { kind: "star", starred }));
            }}
          >
            <Icon name="star" size={18} />
          </button>
          <button
            type="button"
            title={t("Encaminhar")}
            aria-label={t("Encaminhar")}
            disabled={!canForwardAll(inOrder(msgs, selected))}
            className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text disabled:opacity-40"
            onClick={() => setBulkForward(true)}
          >
            <Icon name="forward" size={18} />
          </button>
          <button
            type="button"
            title={t("Apagar para mim")}
            aria-label={t("Apagar para mim")}
            className="flex h-9 w-9 items-center justify-center rounded-full text-danger hover:bg-surface-2"
            onClick={() => setBulkDelete(true)}
          >
            <Icon name="trash" size={18} />
          </button>
          {bulkForward && (
            <ForwardDialog
              chat={chat.jid}
              ids={inOrder(msgs, selected).map((m) => m.id)}
              onClose={() => {
                setBulkForward(false);
                setSelected(new Set());
              }}
            />
          )}
          {bulkDelete && (
            <div role="dialog" aria-label={t("Apagar mensagens")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
              <div className="flex w-full max-w-sm flex-col gap-3 rounded-2xl bg-surface p-5 shadow-2xl">
                <p className="m-0 font-medium">{plural(selected.size, "Apagar {n} mensagem só para você?", "Apagar {n} mensagens só para você?")}</p>
                <p className="m-0 text-xs text-muted">{t("Somem deste computador e dos outros aparelhos desta conta; os outros participantes continuam vendo.")}</p>
                <div className="flex justify-end gap-2">
                  <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={() => setBulkDelete(false)}>
                    {t("Cancelar")}
                  </button>
                  <button
                    type="button"
                    className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white"
                    onClick={() => {
                      setBulkDelete(false);
                      // Somem na hora; só apagam de verdade se não desfizer em alguns segundos.
                      const ids = inOrder(msgs, selected).map((x) => x.id);
                      const jid = chat.jid;
                      setSelected(new Set());
                      later(
                        plural(ids.length, "{n} mensagem apagada", "{n} mensagens apagadas"),
                        async () => {
                          for (const id of ids) await commands.messageAction(jid, id, { kind: "delete_for_me" });
                        },
                        { hide: ids.map((id) => hideKey(jid, id)), onError: (e) => setError(errorText(e)) },
                      );
                    }}
                  >
                    {t("Apagar para mim")}
                  </button>
                </div>
              </div>
            </div>
          )}
        </footer>
      ) : sendBlockedReason(group) ? (
        <footer className="shrink-0 bg-surface px-6 py-4 text-center text-sm text-muted">{sendBlockedReason(group)}</footer>
      ) : (
      <>
      <ScheduledBar chat={chat.jid} />
      <Composer
        chat={chat.jid}
        group={isGroup}
        replyTo={replyTo}
        replyChat={replyChat}
        editing={editing}
        onCancel={() => {
          setReplyTo(null);
          setReplyChat(null);
          setEditing(null);
        }}
        onSent={() => {
          const wasEditing = editing != null;
          setReplyTo(null);
          setReplyChat(null);
          setEditing(null);
          if (!wasEditing) list.current?.scrollToIndex({ index: "LAST", behavior: "smooth" });
        }}
      />
      </>
      )}
    </div>
    {!isGroup && panel && chat.jid.endsWith("@s.whatsapp.net") && (
      <ContactPanel jid={chat.jid} onClose={() => setPanel(false)} onOpenChat={(j) => onOpenChat?.(j)} />
    )}
    {isGroup && panel && (
      <GroupPanel jid={chat.jid} group={group} title={chat.title} onClose={() => setPanel(false)} onOpenChat={(j) => onOpenChat?.(j)} />
    )}
    </div>
  );
}
