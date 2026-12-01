// Canal (H01, H02, H04, H06): publicações com a contagem de reações, reagir, carregar as anteriores, silenciar,
// deixar de seguir e copiar o link. Dono e administradores (H05) publicam texto ou enquete e editam o canal.
import { lazy, Suspense, useCallback, useEffect, useRef, useState } from "react";
import { commands, type ChannelPostView, type ChannelView as Channel } from "../../lib/ipc/bindings";
import { formatDayLabel, formatMessageTime, sameDay } from "../../lib/format";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { RichText } from "../chats/RichText";
import { MediaBlock } from "../chats/MediaBlock";
import { currentLang, errorText, t } from "../../lib/i18n";
import { EditChannelDialog } from "./ChannelDialogs";

const PollDialog = lazy(() => import("../chats/PollDialog").then((m) => ({ default: m.PollDialog })));

const QUICK = ["👍", "❤️", "😂", "😮", "😢", "🙏"];

function compact(n: number): string {
  if (n >= 1_000_000) return t("{0} mi", { 0: (n / 1_000_000).toLocaleString(currentLang(), { maximumFractionDigits: 1 }) });
  if (n >= 1_000) return t("{0} mil", { 0: (n / 1_000).toLocaleString(currentLang(), { maximumFractionDigits: 1 }) });
  return String(n);
}

export function ChannelView({ channel, onLeft }: { channel: Channel; onLeft: () => void }) {
  const [posts, setPosts] = useState<ChannelPostView[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [reactFor, setReactFor] = useState<string | null>(null);
  const [confirmLeave, setConfirmLeave] = useState(false);
  const [editing, setEditing] = useState(false);
  const [polling, setPolling] = useState(false);
  const [draft, setDraft] = useState("");
  const [posting, setPosting] = useState(false);
  const end = useRef<HTMLDivElement>(null);
  const admin = channel.role === "owner" || channel.role === "admin";

  const load = useCallback(
    (older: boolean) => {
      setBusy(true);
      return commands
        .channelPosts(channel.jid, older)
        .then((p) => setPosts(p as ChannelPostView[]))
        .catch((e: unknown) => setError(errorText(e)))
        .finally(() => setBusy(false));
    },
    [channel.jid],
  );

  useEffect(() => {
    setPosts(null);
    void load(false).then(() => end.current?.scrollIntoView());
  }, [load]);

  const react = (id: string, emoji: string) => {
    setReactFor(null);
    void commands.reactChannel(channel.jid, id, emoji).then(
      () => setNote(t("Você reagiu com {0}. A contagem atualiza em instantes.", { 0: emoji })),
      (e: unknown) => setError(errorText(e)),
    );
  };

  return (
    <div className="flex h-full flex-col bg-chat">
      <header className="flex h-16 shrink-0 items-center gap-3 border-b border-border bg-surface px-5">
        <Avatar id={channel.jid} name={channel.name} size={40} />
        <div className="min-w-0 flex-1">
          <h2 className="m-0 flex items-center gap-1.5 truncate text-base font-semibold">
            {channel.name}
            {channel.verified && (
              <span title={t("Canal verificado")} className="text-accent">
                <Icon name="check" size={15} />
              </span>
            )}
          </h2>
          <p className="m-0 truncate text-xs text-muted">
            {t("Canal ·")} {compact(channel.followers ?? 0)} {t("seguidores")}{channel.muted ? t(" · silenciado") : ""}
          </p>
        </div>
        {channel.link && (
          <button
            type="button"
            aria-label={t("Copiar link do canal")}
            title={t("Copiar link do canal")}
            className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
            onClick={() => void navigator.clipboard.writeText(channel.link!).then(() => setNote(t("Link copiado.")))}
          >
            <Icon name="copy" size={18} />
          </button>
        )}
        <button
          type="button"
          className="rounded-lg px-2.5 py-1.5 text-sm text-muted hover:bg-surface-2 hover:text-text"
          onClick={() => void commands.muteChannel(channel.jid, !channel.muted).catch((e: unknown) => setError(errorText(e)))}
        >
          {channel.muted ? t("Reativar") : t("Silenciar")}
        </button>
        {admin && (
          <button
            type="button"
            aria-label={t("Editar canal")}
            title={t("Editar canal")}
            className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text"
            onClick={() => setEditing(true)}
          >
            <Icon name="edit" size={18} />
          </button>
        )}
        {channel.role !== "owner" && (
          <button type="button" className="rounded-lg px-2.5 py-1.5 text-sm text-danger hover:bg-surface-2" onClick={() => setConfirmLeave(true)}>
            {t("Deixar de seguir")}
          </button>
        )}
      </header>
      {(error || note) && (
        <p className={`m-0 px-5 py-1 text-xs ${error ? "text-danger" : "text-muted"}`} role={error ? "alert" : "status"}>
          {error ?? note}
        </p>
      )}
      <div className="min-h-0 flex-1 overflow-y-auto px-[8%] py-4" onClick={() => reactFor && setReactFor(null)}>
        {posts && posts.length > 0 && (
          <div className="mb-3 flex justify-center">
            <button type="button" disabled={busy} className="rounded-full bg-surface px-3 py-1 text-xs text-muted shadow-sm hover:text-text disabled:opacity-50" onClick={() => void load(true)}>
              {busy ? t("Carregando…") : t("Carregar publicações anteriores")}
            </button>
          </div>
        )}
        {posts?.length === 0 && <p className="text-center text-sm text-muted">{t("Nenhuma publicação ainda.")}</p>}
        {posts?.map((p, i) => {
          const m = p.message;
          const prev = posts[i - 1]?.message;
          return (
            <div key={m.id}>
              {(!prev || !sameDay(prev.ts_ms, m.ts_ms)) && (
                <div className="my-3 flex justify-center">
                  <span className="rounded-lg bg-surface px-3 py-1 text-xs font-medium text-muted">{formatDayLabel(m.ts_ms)}</span>
                </div>
              )}
              <article className="group relative mb-3 max-w-[640px] rounded-bubble rounded-bl-md bg-bubble-in px-3.5 pb-1.5 pt-2.5 text-[14.5px] leading-[1.45] text-bubble-in-text shadow-[0_1px_1px_rgb(0_0_0/0.06)]">
                {m.media && !m.revoked && <MediaBlock chat={channel.jid} m={m} onError={setError} />}
                {m.revoked ? (
                  <i className="opacity-75">{t("Publicação apagada")}</i>
                ) : m.body ? (
                  <RichText text={m.body} />
                ) : m.media ? null : (
                  <i className="opacity-80">{m.placeholder ?? t("Publicação")}</i>
                )}
                <div className="mt-1 flex items-center justify-end gap-2 text-[11px] text-muted">{formatMessageTime(m.ts_ms)}</div>
                {!m.revoked && p.server_id != null && (
                  <button
                    type="button"
                    aria-label={t("Reagir")}
                    title={t("Reagir")}
                    className="absolute -right-10 top-1 flex h-8 w-8 items-center justify-center rounded-full text-muted opacity-0 hover:bg-surface hover:text-text group-hover:opacity-100"
                    onClick={(e) => (e.stopPropagation(), setReactFor(reactFor === m.id ? null : m.id))}
                  >
                    <Icon name="smile" size={17} />
                  </button>
                )}
                {reactFor === m.id && (
                  <div role="menu" className="absolute -top-11 right-0 z-20 flex gap-0.5 rounded-full border border-border bg-surface p-1 shadow-xl" onClick={(e) => e.stopPropagation()}>
                    {QUICK.map((e) => (
                      <button key={e} type="button" role="menuitem" aria-label={t("Reagir com {0}", { 0: e })} className="flex h-9 w-9 items-center justify-center rounded-full text-xl hover:bg-surface-2" onClick={() => react(m.id, e)}>
                        {e}
                      </button>
                    ))}
                  </div>
                )}
                {p.reactions.length > 0 && (
                  <div className="-mb-4 mt-1 flex flex-wrap gap-1">
                    {p.reactions.map((r) => (
                      <span key={r.emoji} className="inline-flex items-center gap-1 rounded-full border border-border bg-surface px-1.5 py-0.5 text-xs shadow-sm">
                        <span className="text-sm leading-none">{r.emoji}</span>
                        <span className="text-muted">{compact(r.count ?? 0)}</span>
                      </span>
                    ))}
                  </div>
                )}
              </article>
              {p.reactions.length > 0 && <div className="h-4" />}
            </div>
          );
        })}
        <div ref={end} />
      </div>
      {admin ? (
        <form
          className="flex shrink-0 items-end gap-2 bg-surface px-4 py-3"
          onSubmit={(e) => {
            e.preventDefault();
            if (!draft.trim() || posting) return;
            setPosting(true);
            setError(null);
            void commands
              .postChannel(channel.jid, draft)
              .then(() => {
                setDraft("");
                setNote(t("Publicado."));
                // O servidor leva um instante para devolver a publicação nova.
                setTimeout(() => void load(false).then(() => end.current?.scrollIntoView()), 1500);
              }, (err: unknown) => setError(errorText(err)))
              .finally(() => setPosting(false));
          }}
        >
          <button type="button" aria-label={t("Criar enquete")} title={t("Criar enquete")} className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text" onClick={() => setPolling(true)}>
            <Icon name="poll" size={20} />
          </button>
          <textarea
            rows={1}
            value={draft}
            aria-label={t("Publicação")}
            placeholder={t("Escreva uma publicação")}
            className="max-h-40 min-h-[40px] min-w-0 flex-1 resize-none rounded-[20px] border border-border bg-surface-2 px-4 py-2.5 text-[14.5px] leading-5 outline-none focus:border-accent/60"
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                e.currentTarget.form?.requestSubmit();
              }
            }}
          />
          <button type="submit" aria-label={t("Publicar")} title={t("Publicar")} disabled={!draft.trim() || posting} className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-accent text-on-accent disabled:bg-surface-2 disabled:text-muted">
            <Icon name="send" size={18} />
          </button>
        </form>
      ) : (
        <footer className="shrink-0 bg-surface px-6 py-3 text-center text-xs text-muted">{t("Só os administradores publicam neste canal.")}</footer>
      )}
      {editing && <EditChannelDialog channel={channel} onClose={() => setEditing(false)} onDeleted={onLeft} />}
      {polling && (
        <Suspense fallback={null}>
          <PollDialog
            chat={channel.jid}
            onClose={() => setPolling(false)}
            submit={(q, opts, multiple) => commands.postChannelPoll(channel.jid, q, opts, multiple)}
            onSent={() => {
              setPolling(false);
              setNote(t("Publicado."));
              setTimeout(() => void load(false).then(() => end.current?.scrollIntoView()), 1500);
            }}
          />
        </Suspense>
      )}
      {confirmLeave && (
        <div role="dialog" aria-label={t("Deixar de seguir")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
          <div className="flex w-full max-w-sm flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl">
            <p className="m-0 text-base font-medium">{t("Deixar de seguir")} {channel.name}?</p>
            <p className="m-0 text-muted">{t("As publicações deixam de chegar. Você pode seguir de novo pelo link.")}</p>
            <div className="flex justify-end gap-2">
              <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface-2" onClick={() => setConfirmLeave(false)}>
                {t("Cancelar")}
              </button>
              <button
                type="button"
                className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white"
                onClick={() => {
                  setConfirmLeave(false);
                  void commands.unfollowChannel(channel.jid).then(onLeft, (e: unknown) => setError(errorText(e)));
                }}
              >
                {t("Deixar de seguir")}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
