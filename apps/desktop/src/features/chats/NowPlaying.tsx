// Barra "Tocando agora" (D07): aparece no topo da lista enquanto um áudio toca no player único do app, inclusive
// depois de trocar de conversa. Pausa, troca a velocidade, para, e o nome leva de volta à conversa.
import { formatClock } from "../../lib/format";
import { currentLang, t } from "../../lib/i18n";
import { nextSpeed, usePlayer, voicePlayer } from "../../lib/voicePlayer";
import { Icon } from "../../ui/Icon";

export function NowPlaying({ onOpenChat }: { onOpenChat: (jid: string) => void }) {
  const p = usePlayer();
  const track = p.track;
  if (!track) return null;
  const name = track.title || (track.voice ? t("Mensagem de voz") : t("Áudio"));
  return (
    <div className="flex items-center gap-2 border-b border-border bg-accent-soft px-3 py-1.5 text-sm" role="region" aria-label={t("Tocando agora")}>
      <button
        type="button"
        className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-accent text-on-accent"
        aria-label={p.playing ? t("Pausar") : t("Continuar")}
        onClick={() => voicePlayer.toggle()}
      >
        {p.playing ? <span className="text-xs font-bold">❚❚</span> : "▶"}
      </button>
      <button type="button" className="min-w-0 flex-1 truncate text-left" title={t("Ir para a conversa")} onClick={() => onOpenChat(track.chat)}>
        <span className="font-medium">{name}</span>
        <span className="tabular-nums text-muted">
          {" · "}
          {formatClock(p.time)}
          {p.duration > 0 ? ` / ${formatClock(p.duration)}` : ""}
        </span>
      </button>
      <button
        type="button"
        className="shrink-0 rounded-full bg-black/10 px-2 py-1 text-xs font-semibold"
        aria-label={t("Velocidade {0}×", { 0: p.speed })}
        title={t("Velocidade")}
        onClick={() => voicePlayer.setSpeed(nextSpeed(p.speed))}
      >
        {p.speed.toLocaleString(currentLang())}
        {t("×")}
      </button>
      <button type="button" className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-muted hover:bg-black/10 hover:text-text" aria-label={t("Parar")} title={t("Parar")} onClick={() => voicePlayer.stop()}>
        <Icon name="close" size={16} />
      </button>
    </div>
  );
}
