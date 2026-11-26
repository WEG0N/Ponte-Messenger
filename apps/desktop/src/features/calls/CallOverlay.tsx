// Janela da chamada (J01, J02, J05): chamada recebida com Atender/Recusar; chamada em andamento com o cronômetro,
// mudo e desligar. Fica por cima de tudo enquanto houver chamada, e mostra o motivo do fim por um instante.
import { useEffect, useState } from "react";
import { commands, events, type ActiveCall } from "../../lib/ipc/bindings";
import { phaseLabel } from "../../lib/calls";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../chats/Avatar";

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
  const canAccept = !call.video;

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
    <div role="dialog" aria-label={incoming ? `Chamada de ${call.name}` : `Chamada com ${call.name}`} className="fixed right-5 top-14 z-[60] w-[320px] overflow-hidden rounded-2xl bg-[#101614] text-white shadow-2xl ring-1 ring-white/10">
      <div className="flex flex-col items-center gap-2 px-5 pb-4 pt-6 text-center">
        <span className={incoming ? "animate-pulse rounded-full ring-4 ring-accent/60" : "rounded-full"}>
          <Avatar id={call.peer} name={call.name} size={72} />
        </span>
        <div className="max-w-full truncate text-lg font-semibold">{call.name}</div>
        <div className={`text-sm ${ended ? "text-white/70" : "text-white/80"}`} aria-live="polite">
          {phaseLabel(call, now)}
          {call.muted && !ended ? " · mudo" : ""}
        </div>
        {incoming && !canAccept && <div className="text-xs text-white/60">Atenda chamadas de vídeo pelo celular por enquanto.</div>}
        {error && <div className="text-xs text-[#ff8a80]">{error}</div>}
      </div>
      {!ended && (
        <div className="flex items-center justify-center gap-5 bg-white/5 px-5 py-4">
          {incoming ? (
            <>
              <button type="button" aria-label="Recusar" title="Recusar" disabled={busy} className="flex h-14 w-14 items-center justify-center rounded-full bg-[#d93025] hover:brightness-110 disabled:opacity-50" onClick={() => void run(commands.rejectCall(call.call_id))}>
                <Icon name="phone" size={24} className="rotate-[135deg]" />
              </button>
              {canAccept && (
                <button type="button" aria-label="Atender" title="Atender" disabled={busy} className="flex h-14 w-14 items-center justify-center rounded-full bg-[#1e8e3e] hover:brightness-110 disabled:opacity-50" onClick={() => void run(commands.acceptCall(call.call_id))}>
                  <Icon name="phone" size={24} />
                </button>
              )}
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
