// Janela da chamada (J01–J07, J10).
//
// - **Recebida:** Atender e Recusar.
// - **Em andamento:** cronômetro, mudo, câmera e desligar, com o vídeo (um quadro por participante, em grade) e a
//   própria imagem no canto.
// - **Em grupo (e por link):** tela compartilhada, reações e mão levantada, além da lista de participantes e da sala
//   de espera para quem administra.
//
// Fica por cima de tudo enquanto houver chamada, e mostra o motivo do fim por um instante.
import { lazy, Suspense, useEffect, useState } from "react";
import { commands, events, type ActiveCall, type MonitorOption } from "../../lib/ipc/bindings";
import {
  CALL_REACTIONS,
  feedName,
  isGroupCall,
  participantLabel,
  phaseLabel,
  qualityInfo,
  visibleReaction,
} from "../../lib/calls";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { AddMembersDialog } from "../groups/AddMembersDialog";
import { VideoFeed } from "./VideoFeed";
import { errorText, t } from "../../lib/i18n";

const DeviceSettings = lazy(() => import("../settings/DeviceSettings").then((m) => ({ default: m.DeviceSettings })));

const round = "flex h-12 w-12 items-center justify-center rounded-full disabled:opacity-40";
const toggle = (on: boolean) => `${round} ${on ? "bg-white text-[#101614]" : "bg-white/15 hover:bg-white/25"}`;

export function CallOverlay() {
  const [call, setCall] = useState<ActiveCall | null>(null);
  const [now, setNow] = useState(Date.now());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Trocar microfone, alto-falante ou câmera sem desligar (J05).
  const [devices, setDevices] = useState(false);
  const [monitors, setMonitors] = useState<MonitorOption[] | null>(null);
  const [reacting, setReacting] = useState(false);
  const [copied, setCopied] = useState(false);
  const [adding, setAdding] = useState(false);

  useEffect(() => {
    void commands.currentCall().then((c) => setCall(c ?? null)).catch(() => {});
    const un = events.callStateEvent.listen((e) => {
      setCall(e.payload ?? null);
      if (!e.payload) {
        setError(null);
        setReacting(false);
      }
    });
    return () => {
      void un.then((f) => f());
    };
  }, []);

  // Cronômetro e tempo de vida das reações.
  const ticking = call?.phase.kind === "live" || (call?.participants.some((p) => p.reaction) ?? false);
  useEffect(() => {
    if (!ticking) return;
    const t = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(t);
  }, [ticking]);

  if (!call) return null;
  const incoming = call.phase.kind === "ringing" && !call.from_me;
  const ended = call.phase.kind === "ended";
  const group = isGroupCall(call);
  const sending = call.camera_on || call.screen_on;
  const feeds = call.feeds;
  const showVideo = !ended && !incoming && (sending || feeds.length > 0 || (call.peer_video && !group));
  const wide = showVideo && (feeds.length > 1 || group);

  const run = async (p: Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await p;
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const grid = feeds.length <= 1 ? "grid-cols-1" : feeds.length <= 4 ? "grid-cols-2" : "grid-cols-3";

  return (
    <div
      role="dialog"
      aria-label={incoming ? t("Chamada de {0}", { 0: call.name }) : t("Chamada com {0}", { 0: call.name })}
      className={`fixed right-5 top-14 z-[60] max-h-[calc(100vh-4.5rem)] overflow-y-auto rounded-2xl bg-[#101614] text-white shadow-2xl ring-1 ring-white/10 ${wide ? "w-[720px]" : showVideo ? "w-[560px]" : "w-[340px]"}`}
    >
      {showVideo && (
        <div className="relative w-full bg-black">
          {feeds.length > 0 ? (
            <div className={`grid ${grid} gap-1`}>
              {feeds.map((f) => {
                const name = feedName(call, f.jid);
                const sharing = f.jid != null && call.participants.some((p) => p.jid === f.jid && p.sharing);
                const speaking = f.jid != null && call.participants.some((p) => p.jid === f.jid && p.speaking);
                return (
                  <div key={f.id} className={`relative aspect-[4/3] ${speaking ? "ring-2 ring-inset ring-accent" : ""}`}>
                    <VideoFeed which={`f/${f.id}`} label={t("Vídeo de {0}", { 0: name })} className={`absolute inset-0 ${sharing ? "[&_img]:object-contain" : ""}`} />
                    {group && (
                      <span className="absolute bottom-1 left-1 max-w-[90%] truncate rounded bg-black/55 px-1.5 py-0.5 text-[11px]">
                        {name}
                        {sharing ? t(" · tela") : ""}
                      </span>
                    )}
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="flex aspect-[4/3] w-full flex-col items-center justify-center gap-2 text-sm text-white/70">
              <Avatar id={call.peer} name={call.name} size={72} />
              {group ? t("Ninguém está com a câmera ligada") : call.peer_video ? t("Aguardando o vídeo…") : t("{0} está sem câmera", { 0: call.name })}
            </div>
          )}
          {sending && (
            <VideoFeed
              which="local"
              mirror={call.camera_on && !call.screen_on}
              label={call.screen_on ? t("Sua tela") : t("Sua câmera")}
              className="absolute bottom-3 right-3 h-[96px] w-[128px] rounded-lg ring-2 ring-white/30"
            />
          )}
          <div className="absolute left-3 top-3 rounded-lg bg-black/50 px-2 py-1 text-xs">
            {call.name} · {phaseLabel(call, now)}
            <QualityBars call={call} />
            {call.muted ? t(" · mudo") : ""}
            {call.screen_on ? t(" · compartilhando a tela") : ""}
          </div>
        </div>
      )}
      {call.peer_wants_video && !ended && (
        <div className="flex items-center justify-between gap-2 bg-accent/20 px-4 py-2 text-sm">
          <span>{call.name} {t("quer ligar o vídeo")}</span>
          <button type="button" disabled={busy} className="rounded-lg bg-accent px-3 py-1 font-medium text-on-accent" onClick={() => void run(commands.setCamera(true))}>
            {t("Ligar câmera")}
          </button>
        </div>
      )}
      <div className={`flex flex-col items-center gap-2 px-5 text-center ${showVideo ? "pb-3 pt-3" : "pb-4 pt-6"}`}>
        {!showVideo && (
          <>
            <span className={incoming ? "animate-pulse rounded-full ring-4 ring-accent/60" : "rounded-full"}>
              <Avatar id={call.peer} name={call.name} size={72} />
            </span>
            <div className="max-w-full truncate text-lg font-semibold">{call.name}</div>
            <div className={`text-sm ${ended ? "text-white/70" : "text-white/80"}`} aria-live="polite">
              {phaseLabel(call, now)}
              <QualityBars call={call} />
              {call.muted && !ended ? t(" · mudo") : ""}
            </div>
          </>
        )}

        {call.link && !ended && (
          <div className="flex w-full items-center gap-2 rounded-lg bg-white/5 px-2 py-1 text-xs">
            <span className="min-w-0 flex-1 truncate text-left text-white/70">{call.link}</span>
            <button
              type="button"
              className="shrink-0 rounded px-2 py-0.5 hover:bg-white/10"
              onClick={() =>
                void navigator.clipboard
                  .writeText(call.link ?? "")
                  .then(() => setCopied(true))
                  .catch((e: unknown) => setError(errorText(e)))
              }
            >
              {copied ? t("Copiado") : t("Copiar link")}
            </button>
          </div>
        )}

        {call.admin && !ended && (
          <div className="flex w-full flex-col gap-1 rounded-lg bg-white/5 px-2 py-2 text-left text-sm">
            <label className="flex items-center justify-between gap-2 text-xs text-white/80">
              <span>{t("Aprovar quem entra pelo link")}</span>
              <input type="checkbox" checked={call.approval} disabled={busy} onChange={(e) => void run(commands.setCallApproval(e.target.checked))} />
            </label>
            {call.waiting.map((w) => (
              <div key={w.jid} className="flex items-center gap-2">
                <Avatar id={w.jid} name={w.name} size={24} />
                <span className="min-w-0 flex-1 truncate">{w.name} {t("quer entrar")}</span>
                <button type="button" disabled={busy} className="rounded px-2 py-0.5 text-xs text-[#ff8a80] hover:bg-white/10" onClick={() => void run(commands.answerWaiting(w.jid, false))}>
                  {t("Recusar")}
                </button>
                <button type="button" disabled={busy} className="rounded bg-accent px-2 py-0.5 text-xs font-medium text-on-accent" onClick={() => void run(commands.answerWaiting(w.jid, true))}>
                  {t("Aprovar")}
                </button>
              </div>
            ))}
          </div>
        )}

        {group && call.participants.length > 0 && (
          <ul className="m-0 flex max-h-40 w-full list-none flex-col gap-1 overflow-y-auto p-0 text-left text-sm">
            {call.participants.map((p) => {
              const r = visibleReaction(p, now);
              return (
                <li key={p.jid} className={`flex items-center gap-2 rounded-lg bg-white/5 px-2 py-1 ${p.speaking ? "ring-2 ring-accent" : ""}`}>
                  <Avatar id={p.jid} name={p.name} size={24} />
                  <span className="min-w-0 flex-1 truncate">{p.name}</span>
                  {p.speaking && <Icon name="mic" size={14} className="text-accent" aria-label={t("{0} está falando", { 0: p.name })} role="img" />}
                  {r && (
                    <span className="text-lg leading-none" aria-label={t("{0} reagiu com {1}", { 0: p.name, 1: r })}>
                      {r}
                    </span>
                  )}
                  {p.hand && <span aria-label={t("{0} levantou a mão", { 0: p.name })}>✋</span>}
                  {p.sharing && <Icon name="monitor" size={14} className="text-white/70" />}
                  <span className="text-xs text-white/60">{participantLabel(p)}</span>
                  {p.state !== "connected" && call.phase.kind === "live" && (
                    <button type="button" disabled={busy} className="rounded px-1.5 py-0.5 text-xs hover:bg-white/10" onClick={() => void run(commands.inviteToCall(p.jid, true))}>
                      {t("Tocar de novo")}
                    </button>
                  )}
                </li>
              );
            })}
          </ul>
        )}
        {group && call.phase.kind === "live" && (
          <button type="button" className="flex items-center gap-1 self-start rounded-lg px-2 py-1 text-xs text-white/80 hover:bg-white/10" onClick={() => setAdding(true)}>
            <Icon name="plus" size={14} /> {t("Adicionar pessoa")}
          </button>
        )}
        {error && <div className="text-xs text-[#ff8a80]">{error}</div>}
      </div>
      {adding && (
        <AddMembersDialog
          layer="z-[70]"
          title={t("Adicionar à chamada")}
          actionLabel={t("Chamar")}
          existing={call.participants.map((p) => p.jid)}
          onClose={() => setAdding(false)}
          onAdd={async (jids) => {
            for (const j of jids) await commands.inviteToCall(j, false);
            setAdding(false);
          }}
        />
      )}

      {reacting && !ended && group && (
        <div className="flex justify-center gap-1 px-5 pb-2" role="group" aria-label={t("Reagir")}>
          {CALL_REACTIONS.map((e) => (
            <button
              key={e}
              type="button"
              className="rounded-full px-2 py-1 text-xl hover:bg-white/10"
              aria-label={t("Reagir com {0}", { 0: e })}
              onClick={() => {
                setReacting(false);
                void run(commands.callReaction(e));
              }}
            >
              {e}
            </button>
          ))}
        </div>
      )}

      {!ended && (
        <div className="flex items-center justify-center gap-4 bg-white/5 px-5 py-4">
          {incoming ? (
            <>
              <button type="button" aria-label={t("Recusar")} title={t("Recusar")} disabled={busy} className="flex h-14 w-14 items-center justify-center rounded-full bg-[#d93025] hover:brightness-110 disabled:opacity-50" onClick={() => void run(commands.rejectCall(call.call_id))}>
                <Icon name="phone" size={24} className="rotate-[135deg]" />
              </button>
              {call.video && (
                <button type="button" aria-label={t("Atender só com áudio")} title={t("Atender só com áudio")} disabled={busy} className="flex h-14 w-14 items-center justify-center rounded-full bg-white/15 hover:bg-white/25 disabled:opacity-50" onClick={() => void run(commands.acceptCall(call.call_id, false))}>
                  <Icon name="phone" size={22} />
                </button>
              )}
              <button
                type="button"
                aria-label={call.video ? t("Atender com vídeo") : t("Atender")}
                title={call.video ? t("Atender com vídeo") : t("Atender")}
                disabled={busy}
                className="flex h-14 w-14 items-center justify-center rounded-full bg-[#1e8e3e] hover:brightness-110 disabled:opacity-50"
                onClick={() => void run(commands.acceptCall(call.call_id, call.video))}
              >
                <Icon name={call.video ? "video" : "phone"} size={24} />
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                aria-label={call.muted ? t("Ativar microfone") : t("Silenciar microfone")}
                aria-pressed={call.muted}
                title={call.muted ? t("Ativar microfone") : t("Silenciar microfone")}
                className={toggle(call.muted)}
                onClick={() => void run(commands.muteCall(!call.muted))}
              >
                <Icon name="mic" size={20} />
              </button>
              <button
                type="button"
                aria-label={call.camera_on ? t("Desligar câmera") : t("Ligar câmera")}
                aria-pressed={call.camera_on}
                title={call.camera_on ? t("Desligar câmera") : t("Ligar câmera")}
                disabled={busy || call.phase.kind === "ringing" || call.awaiting_admission}
                className={toggle(call.camera_on)}
                onClick={() => void run(commands.setCamera(!call.camera_on))}
              >
                <Icon name="video" size={20} />
              </button>
              {group && (
                <>
                  <button
                    type="button"
                    aria-label={call.screen_on ? t("Parar de compartilhar a tela") : t("Compartilhar a tela")}
                    aria-pressed={call.screen_on}
                    title={call.screen_on ? t("Parar de compartilhar a tela") : t("Compartilhar a tela")}
                    disabled={busy || call.phase.kind !== "live"}
                    className={toggle(call.screen_on)}
                    onClick={() => {
                      if (call.screen_on) return void run(commands.shareScreen(false, null));
                      // Mais de um monitor: escolher qual (J06).
                      void commands
                        .listMonitors()
                        .then((ms) => (ms.length > 1 ? setMonitors(ms) : void run(commands.shareScreen(true, ms[0]?.id ?? null))))
                        .catch(() => void run(commands.shareScreen(true, null)));
                    }}
                  >
                    <Icon name="monitor" size={20} />
                  </button>
                  <button
                    type="button"
                    aria-label={call.hand_raised ? t("Abaixar a mão") : t("Levantar a mão")}
                    aria-pressed={call.hand_raised}
                    title={call.hand_raised ? t("Abaixar a mão") : t("Levantar a mão")}
                    disabled={busy || call.phase.kind !== "live"}
                    className={`${toggle(call.hand_raised)} text-lg`}
                    onClick={() => void run(commands.raiseHand(!call.hand_raised))}
                  >
                    ✋
                  </button>
                  <button
                    type="button"
                    aria-label={t("Reagir")}
                    aria-expanded={reacting}
                    title={t("Reagir")}
                    disabled={call.phase.kind !== "live"}
                    className={toggle(reacting)}
                    onClick={() => setReacting((r) => !r)}
                  >
                    <Icon name="smile" size={20} />
                  </button>
                </>
              )}
              <span className="relative">
                <button
                  type="button"
                  aria-label={t("Dispositivos")}
                  title={t("Dispositivos")}
                  aria-expanded={devices}
                  className={toggle(devices)}
                  onClick={() => setDevices((d) => !d)}
                >
                  <Icon name="settings" size={20} />
                </button>
                {devices && (
                  <div className="absolute bottom-16 left-1/2 z-20 w-80 -translate-x-1/2 rounded-xl bg-surface p-1 text-text shadow-xl">
                    <Suspense fallback={null}>
                      <DeviceSettings />
                    </Suspense>
                  </div>
                )}
                {monitors && (
                  <div role="menu" aria-label={t("O que compartilhar?")} className="absolute bottom-16 left-1/2 z-20 max-h-[60vh] w-80 -translate-x-1/2 overflow-y-auto rounded-xl bg-surface p-1 text-sm text-text shadow-xl">
                    <p className="m-0 px-3 py-2 font-medium">{t("O que compartilhar?")}</p>
                    {monitors.map((m) => (
                      <button
                        key={m.id}
                        type="button"
                        role="menuitem"
                        className="flex w-full truncate rounded-lg px-3 py-2 text-left hover:bg-surface-2"
                        title={m.label}
                        onClick={() => {
                          setMonitors(null);
                          void run(commands.shareScreen(true, m.id));
                        }}
                      >
                        {m.label}
                      </button>
                    ))}
                    <button type="button" role="menuitem" className="flex w-full rounded-lg px-3 py-2 text-left text-muted hover:bg-surface-2" onClick={() => setMonitors(null)}>
                      {t("Cancelar")}
                    </button>
                  </div>
                )}
              </span>
              <button
                type="button"
                aria-label={t("Desligar")}
                title={t("Desligar")}
                disabled={busy || (call.call_id === "" && !call.awaiting_admission)}
                className="flex h-14 w-14 items-center justify-center rounded-full bg-[#d93025] hover:brightness-110 disabled:opacity-50"
                onClick={() => void run(call.awaiting_admission && call.call_id === "" ? commands.cancelCallJoin() : commands.endCall(call.call_id))}
              >
                <Icon name="phone" size={24} className="rotate-[135deg]" />
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}

/** Sinal da conexão (0.1.14): três barras; as acesas dizem a qualidade, e o rótulo fica no título e no leitor de tela. */
function QualityBars({ call }: { call: ActiveCall }) {
  const q = qualityInfo(call);
  if (!q) return null;
  const color = q.level === "good" ? "#4ade80" : q.level === "unstable" ? "#facc15" : "#f87171";
  return (
    <span className="ml-1.5 inline-flex items-end gap-[2px] align-baseline" title={q.label} role="img" aria-label={q.label}>
      {[1, 2, 3].map((n) => (
        <span
          key={n}
          className="inline-block w-[3px] rounded-sm"
          style={{ height: 4 + n * 3, background: n <= q.bars ? color : "rgba(255,255,255,0.3)" }}
        />
      ))}
    </span>
  );
}
