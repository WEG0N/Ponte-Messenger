// Aba Status (I01): meu status, recentes, vistos e silenciados (últimas 24 horas). O anel em volta da foto fica
// destacado enquanto houver status não visto.
import { useEffect, useState } from "react";
import { commands, events, type ChannelView, type StatusOverview, type StatusPerson, type StatusPrivacyView } from "../../lib/ipc/bindings";
import { StatusPrivacyDialog } from "./StatusPrivacyDialog";
import { FollowChannelDialog } from "../channels/FollowChannelDialog";
import { CreateChannelDialog } from "../channels/ChannelDialogs";
import { formatChatTime } from "../../lib/format";
import { splitPeople } from "../../lib/statusLook";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { errorText, t } from "../../lib/i18n";

export type StatusTarget = { kind: "me" } | { kind: "person"; jid: string } | { kind: "compose"; mode: "text" | "media" | "voice" } | { kind: "channel"; jid: string };

function Ring({ id, name, unseen, size = 46, mine = false }: { id: string; name: string; unseen: boolean; size?: number; mine?: boolean }) {
  return (
    <span className={`rounded-full p-[2.5px] ${unseen ? "bg-accent" : mine ? "bg-transparent" : "bg-border"}`}>
      <span className="block rounded-full bg-surface p-[2px]">
        <Avatar id={id} name={name} size={size} />
      </span>
    </span>
  );
}

export function StatusList({ selected, onOpen }: { selected: StatusTarget | null; onOpen: (t: StatusTarget) => void }) {
  const [data, setData] = useState<StatusOverview | null>(null);
  const [privacy, setPrivacy] = useState<StatusPrivacyView | null>(null);
  const [editingPrivacy, setEditingPrivacy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showMuted, setShowMuted] = useState(false);
  const [channels, setChannels] = useState<ChannelView[]>([]);
  const [following, setFollowing] = useState(false);
  const [creating, setCreating] = useState(false);

  // Canais (H01): atualiza a lista no servidor ao abrir a aba; depois, só do banco.
  useEffect(() => {
    const load = (refresh: boolean) =>
      commands
        .listChannels(refresh)
        .then((c) => setChannels(c as ChannelView[]))
        .catch(() => {});
    void load(true);
    const un = events.chatsChangedEvent.listen(() => void load(false));
    return () => {
      void un.then((f) => f());
    };
  }, []);

  useEffect(() => {
    const load = () =>
      commands
        .statusOverview()
        .then((o) => setData(o as StatusOverview))
        .catch((e: unknown) => setError(errorText(e)));
    load();
    void commands.statusPrivacy().then((p) => setPrivacy((p as StatusPrivacyView | null) ?? null)).catch(() => {});
    const un = events.chatsChangedEvent.listen(() => load());
    return () => {
      void un.then((f) => f());
    };
  }, []);

  const parts = data ? splitPeople(data) : { recent: [], viewed: [], muted: [] };
  const isSel = (jid: string) => selected?.kind === "person" && selected.jid === jid;

  const row = (p: StatusPerson) => (
    <button
      key={p.jid}
      type="button"
      className={`flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left ${isSel(p.jid) ? "bg-surface-2" : "hover:bg-surface-2"}`}
      onClick={() => onOpen({ kind: "person", jid: p.jid })}
    >
      <Ring id={p.jid} name={p.name} unseen={!p.all_viewed && !p.muted} />
      <div className="min-w-0 flex-1">
        <div className="truncate text-[15px] font-medium">{p.name}</div>
        <div className="text-xs text-muted">
          {formatChatTime(p.last_ms)}
          {p.items.length > 1 ? t(" · {0} atualizações", { 0: p.items.length }) : ""}
        </div>
      </div>
    </button>
  );

  const head = (t: string) => <h2 className="m-0 px-3 pb-1 pt-4 text-xs font-medium uppercase tracking-wide text-muted">{t}</h2>;
  const mine = data?.mine ?? [];

  return (
    <div className="flex h-full flex-col">
      <header className="px-4 pb-2 pt-5">
        <h1 className="m-0 text-xl font-semibold">{t("Status")}</h1>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-4">
        {error && <p className="px-3 text-sm text-danger">{error}</p>}
        <div className={`flex items-center gap-3 rounded-xl px-2.5 py-2 ${selected?.kind === "me" ? "bg-surface-2" : ""}`}>
          <button type="button" className="flex min-w-0 flex-1 items-center gap-3 text-left" onClick={() => (mine.length ? onOpen({ kind: "me" }) : onOpen({ kind: "compose", mode: "text" }))}>
            <Ring id="me" name={t("Você")} unseen={false} mine />
            <div className="min-w-0">
              <div className="text-[15px] font-medium">{t("Meu status")}</div>
              <div className="text-xs text-muted">{mine.length ? `${mine.length} ${mine.length === 1 ? "atualização" : "atualizações"} · ${formatChatTime(mine[mine.length - 1]!.message.ts_ms)}` : t("Clique para publicar")}</div>
            </div>
          </button>
          <button type="button" aria-label={t("Status de texto")} title={t("Status de texto")} className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text" onClick={() => onOpen({ kind: "compose", mode: "text" })}>
            <Icon name="edit" size={18} />
          </button>
          <button type="button" aria-label={t("Status de voz")} title={t("Status de voz")} className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text" onClick={() => onOpen({ kind: "compose", mode: "voice" })}>
            <Icon name="mic" size={18} />
          </button>
          <button type="button" aria-label={t("Foto ou vídeo")} title={t("Foto ou vídeo")} className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text" onClick={() => onOpen({ kind: "compose", mode: "media" })}>
            <Icon name="attach" size={18} />
          </button>
        </div>
        {data && data.people.length === 0 && <p className="px-4 py-8 text-center text-sm text-muted">{t("Nenhum status nas últimas 24 horas.")}</p>}
        {parts.recent.length > 0 && head("Recentes")}
        {parts.recent.map(row)}
        {parts.viewed.length > 0 && head("Vistos")}
        {parts.viewed.map(row)}
        {parts.muted.length > 0 && (
          <button type="button" className="mt-3 flex w-full items-center justify-between px-3 py-1 text-xs font-medium uppercase tracking-wide text-muted hover:text-text" onClick={() => setShowMuted((v) => !v)} aria-expanded={showMuted}>
            {t("Silenciados (")}{parts.muted.length})
            <Icon name="back" size={14} className={showMuted ? "rotate-90" : "-rotate-90"} />
          </button>
        )}
        {showMuted && parts.muted.map(row)}

        <div className="mt-5 flex items-center justify-between px-3 pb-1">
          <h2 className="m-0 text-xs font-medium uppercase tracking-wide text-muted">{t("Canais")}</h2>
          <span className="flex gap-1">
            <button type="button" aria-label={t("Criar canal")} title={t("Criar canal")} className="flex h-8 w-8 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text" onClick={() => setCreating(true)}>
              <Icon name="edit" size={17} />
            </button>
            <button type="button" aria-label={t("Seguir canal")} title={t("Seguir canal")} className="flex h-8 w-8 items-center justify-center rounded-full text-muted hover:bg-surface-2 hover:text-text" onClick={() => setFollowing(true)}>
              <Icon name="plus" size={18} />
            </button>
          </span>
        </div>
        {channels.length === 0 && <p className="px-3 py-2 text-xs text-muted">{t("Você não segue nenhum canal. Siga pelo link de um canal.")}</p>}
        {channels.map((ch) => {
          const sel = selected?.kind === "channel" && selected.jid === ch.jid;
          return (
            <button
              key={ch.jid}
              type="button"
              className={`flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left ${sel ? "bg-surface-2" : "hover:bg-surface-2"}`}
              onClick={() => onOpen({ kind: "channel", jid: ch.jid })}
            >
              <Avatar id={ch.jid} name={ch.name} size={46} />
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className="min-w-0 flex-1 truncate text-[15px] font-medium">{ch.name}</span>
                  {ch.last_ms != null && <span className={`shrink-0 text-xs ${ch.unread > 0 ? "text-accent" : "text-muted"}`}>{formatChatTime(ch.last_ms)}</span>}
                </div>
                <div className="flex items-center gap-2">
                  <span className="min-w-0 flex-1 truncate text-xs text-muted">{ch.last_preview ?? t("Canal")}</span>
                  {ch.unread > 0 && !ch.muted && <span className="flex h-5 min-w-5 items-center justify-center rounded-full bg-accent px-1.5 text-[11px] font-semibold text-on-accent">{ch.unread}</span>}
                </div>
              </div>
            </button>
          );
        })}
      </div>
      {creating && (
        <CreateChannelDialog
          onClose={() => setCreating(false)}
          onCreated={(jid) => {
            setCreating(false);
            void commands.listChannels(false).then((c) => setChannels(c as ChannelView[]));
            onOpen({ kind: "channel", jid });
          }}
        />
      )}
      {following && (
        <FollowChannelDialog
          onClose={() => setFollowing(false)}
          onFollowed={(jid) => {
            setFollowing(false);
            void commands.listChannels(true).then((c) => setChannels(c as ChannelView[]));
            onOpen({ kind: "channel", jid });
          }}
        />
      )}
      <p className="m-0 flex items-start gap-2 border-t border-border px-4 py-3 text-xs text-muted">
        <Icon name="lock" size={14} className="mt-0.5 shrink-0" />
        <span className="flex-1">
          {t("Quem vê seus status:")} {privacy?.label ?? t("ainda não sincronizado")}
        </span>
        {privacy && (
          <button type="button" className="shrink-0 rounded px-1 text-accent hover:underline" onClick={() => setEditingPrivacy(true)}>
            {t("Mudar")}
          </button>
        )}
      </p>
      {editingPrivacy && (
        <StatusPrivacyDialog
          current={privacy}
          onClose={() => setEditingPrivacy(false)}
          onSaved={(p) => {
            setPrivacy(p);
            setEditingPrivacy(false);
          }}
        />
      )}
    </div>
  );
}
