// Janela da chamada (J01, J02, J05): chamada recebida com Atender/Recusar; chamada em andamento com o cronômetro,
// mudo e desligar. Fica por cima de tudo enquanto houver chamada, e mostra o motivo do fim por um instante.
import { useEffect, useState } from "react";
import { commands, events, type ActiveCall } from "../../lib/ipc/bindings";
import { participantLabel, phaseLabel } from "../../lib/calls";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";
import { VideoFeed } from "./VideoFeed";

export function CallOverlay() {
  const [call, setCall] = useState<ActiveCall | null>(null);
  const [now, setNow] = useState(Date.now());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void commands.currentCall().then((c) => setCall(c ?? null)).catch(() => {});
    const un = events.callStateEvent.listen((e) => {
      setCall(e.payload ?? null);
      if (!e.payload) setError(null);
    });
    return () => {
      void un.then((f) => f());
    };
  }, []);

  useEffect(() => {
    if (call?.phase.kind !== "live") return;
    const t = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(t);
  }, [call?.phase.kind]);

  if (!call) return null;
  const incoming = call.phase.kind === "ringing" && !call.from_me;
  const ended = call.phase.kind === "ended";
  const showVideo = !ended && !incoming && (call.camera_on || call.peer_video);

  const run = async (p: Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await p;
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-label={incoming ? `Chamada de ${call.name}` : `Chamada com ${call.name}`}
      className={`fixed right-5 top-14 z-[60] overflow-hidden rounded-2xl bg-[#101614] text-white shadow-2xl ring-1 ring-white/10 ${showVideo ? "w-[560px]" : "w-[320px]"}`}
    >
      {showVideo && (
        <div className="relative aspect-[4/3] w-full">
          {call.peer_video ? <VideoFeed which="remote" className="absolute inset-0" /> : (
            <div className="absolute inset-0 flex flex-col items-center justify-center gap-2 text-sm text-white/70">
              <Avatar id={call.peer} name={call.name} size={72} />
              {call.name} está sem câmera
            </div>
          )}
          {call.camera_on && <VideoFeed which="local" mirror className="absolute bottom-3 right-3 h-[96px] w-[128px] rounded-lg ring-2 ring-white/30" />}
          <div className="absolute left-3 top-3 rounded-lg bg-black/50 px-2 py-1 text-xs">
            {call.name} · {phaseLabel(call, now)}
            {call.muted ? " · mudo" : ""}
          </div>
        </div>
      )}
      {call.peer_wants_video && !ended && (
        <div className="flex items-center justify-between gap-2 bg-accent/20 px-4 py-2 text-sm">
          <span>{call.name} quer ligar o vídeo</span>
          <button type="button" disabled={busy} className="rounded-lg bg-accent px-3 py-1 font-medium text-on-accent" onClick={() => void run(commands.setCamera(true))}>
            Ligar câmera
          </button>
        </div>
      )}
      <div className={`flex flex-col items-center gap-2 px-5 text-center ${showVideo ? "hidden" : "pb-4 pt-6"}`}>
        <span className={incoming ? "animate-pulse rounded-full ring-4 ring-accent/60" : "rounded-full"}>
          <Avatar id={call.peer} name={call.name} size={72} />
        </span>
        <div className="max-w-full truncate text-lg font-semibold">{call.name}</div>
        <div className={`text-sm ${ended ? "text-white/70" : "text-white/80"}`} aria-live="polite">
          {phaseLabel(call, now)}
          {call.muted && !ended ? " · mudo" : ""}
        </div>

        {call.group && call.participants.length > 0 && (
          <ul className="m-0 flex max-h-40 w-full list-none flex-col gap-1 overflow-y-auto p-0 text-left text-sm">
            {call.participants.map((p) => (
              <li key={p.jid} className="flex items-center gap-2 rounded-lg bg-white/5 px-2 py-1">
                <Avatar id={p.jid} name={p.name} size={24} />
                <span className="min-w-0 flex-1 truncate">{p.name}</span>
                <span className="text-xs text-white/60">{participantLabel(p)}</span>
              </li>
            ))}
          </ul>
        )}
        {error && <div className="text-xs text-[#ff8a80]">{error}</div>}
      </div>
      {!ended && (
        <div className="flex items-center justify-center gap-5 bg-white/5 px-5 py-4">
          {incoming ? (
            <>
              <button type="button" aria-label="Recusar" title="Recusar" disabled={busy} className="flex h-14 w-14 items-center justify-center rounded-full bg-[#d93025] hover:brightness-110 disabled:opacity-50" onClick={() => void run(commands.rejectCall(call.call_id))}>
                <Icon name="phone" size={24} className="rotate-[135deg]" />
              </button>
              {call.video && !call.group && (
                <button type="button" aria-label="Atender só com áudio" title="Atender só com áudio" disabled={busy} className="flex h-14 w-14 items-center justify-center rounded-full bg-white/15 hover:bg-white/25 disabled:opacity-50" onClick={() => void run(commands.acceptCall(call.call_id, false))}>
                  <Icon name="phone" size={22} />
                </button>
              )}
              <button
                type="button"
                aria-label={call.video ? "Atender com vídeo" : "Atender"}
                title={call.video ? "Atender com vídeo" : "Atender"}
                disabled={busy}
                className="flex h-14 w-14 items-center justify-center rounded-full bg-[#1e8e3e] hover:brightness-110 disabled:opacity-50"
                onClick={() => void run(commands.acceptCall(call.call_id, call.video && !call.group))}
              >
                <Icon name={call.video && !call.group ? "video" : "phone"} size={24} />
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                aria-label={call.muted ? "Ativar microfone" : "Silenciar microfone"}
                aria-pressed={call.muted}
                title={call.muted ? "Ativar microfone" : "Silenciar microfone"}
                className={`flex h-12 w-12 items-center justify-center rounded-full ${call.muted ? "bg-white text-[#101614]" : "bg-white/15 hover:bg-white/25"}`}
                onClick={() => void run(commands.muteCall(!call.muted))}
              >
                <Icon name="mic" size={20} />
              </button>
              <button
                type="button"
                aria-label={call.camera_on ? "Desligar câmera" : "Ligar câmera"}
                aria-pressed={call.camera_on}
                title={call.camera_on ? "Desligar câmera" : "Ligar câmera"}
                disabled={busy || call.phase.kind === "ringing" || call.group != null}
                className={`flex h-12 w-12 items-center justify-center rounded-full disabled:opacity-40 ${call.camera_on ? "bg-white text-[#101614]" : "bg-white/15 hover:bg-white/25"}`}
                onClick={() => void run(commands.setCamera(!call.camera_on))}
              >
                <Icon name="video" size={20} />
              </button>
              <button type="button" aria-label="Desligar" title="Desligar" disabled={busy} className="flex h-14 w-14 items-center justify-center rounded-full bg-[#d93025] hover:brightness-110 disabled:opacity-50" onClick={() => void run(commands.endCall(call.call_id))}>
                <Icon name="phone" size={24} className="rotate-[135deg]" />
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}
