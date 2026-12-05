// Player único de áudio do app (D07): um só elemento de áudio para todas as mensagens de voz e áudios. Ele não
// pertence a nenhuma conversa, então continua tocando quando o usuário troca de conversa (a barra "Tocando agora"
// mostra o que toca e permite pausar ou parar). Tocar uma mensagem de voz recebida manda o recibo "reproduzida" ao
// autor uma vez, como o app oficial (mesmo com a confirmação de leitura desligada; aí a biblioteca manda só para
// os outros aparelhos desta conta).
import { useSyncExternalStore } from "react";
import { commands } from "./ipc/bindings";

export type Track = {
  /** Conversa e id da mensagem. */
  chat: string;
  id: string;
  url: string;
  /** Quem mandou, para a barra "Tocando agora". */
  title: string;
  fromMe: boolean;
  /** Autor, em grupos (vai no recibo). */
  sender: string | null;
  /** É mensagem de voz (só ela tem recibo "reproduzida"). */
  voice: boolean;
};

export type PlayerState = {
  track: Track | null;
  playing: boolean;
  /** Segundos. */
  time: number;
  duration: number;
  speed: number;
};

/** Velocidades oferecidas, na ordem do botão. */
export const SPEEDS = [1, 1.5, 2] as const;

export function nextSpeed(s: number): number {
  const i = SPEEDS.indexOf(s as (typeof SPEEDS)[number]);
  return SPEEDS[(i + 1) % SPEEDS.length]!;
}

export const trackKey = (chat: string, id: string) => `${chat}\n${id}`;

let state: PlayerState = { track: null, playing: false, time: 0, duration: 0, speed: 1 };
const subs = new Set<() => void>();
let audio: HTMLAudioElement | null = null;
const played = new Set<string>();

function emit(patch: Partial<PlayerState>) {
  state = { ...state, ...patch };
  for (const f of subs) f();
}

function element(): HTMLAudioElement {
  if (audio) return audio;
  const a = new Audio();
  a.preload = "auto";
  a.addEventListener("play", () => emit({ playing: true }));
  a.addEventListener("pause", () => emit({ playing: false }));
  a.addEventListener("timeupdate", () => emit({ time: a.currentTime }));
  a.addEventListener("loadedmetadata", () => emit({ duration: Number.isFinite(a.duration) ? a.duration : 0 }));
  a.addEventListener("durationchange", () => emit({ duration: Number.isFinite(a.duration) ? a.duration : 0 }));
  // Acabou: a barra "Tocando agora" some e o balão volta ao começo.
  a.addEventListener("ended", () => emit({ track: null, playing: false, time: 0, duration: 0 }));
  audio = a;
  return a;
}

/** O recibo "reproduzida" de uma mensagem de voz recebida, uma vez por mensagem nesta abertura do app. */
function sendPlayed(t: Track) {
  if (t.fromMe || !t.voice) return;
  const k = trackKey(t.chat, t.id);
  if (played.has(k)) return;
  played.add(k);
  void commands.markVoicePlayed(t.chat, t.id, t.sender).catch(() => played.delete(k));
}

export const voicePlayer = {
  /** Toca a faixa; se ela já é a atual, alterna entre tocar e pausar. */
  play(t: Track) {
    const a = element();
    const cur = state.track;
    if (cur && trackKey(cur.chat, cur.id) === trackKey(t.chat, t.id)) {
      if (a.paused) void a.play().catch(() => {});
      else a.pause();
      return;
    }
    a.src = t.url;
    a.playbackRate = state.speed;
    emit({ track: t, time: 0, duration: 0 });
    void a.play().then(() => sendPlayed(t)).catch(() => {});
  },
  toggle() {
    const a = audio;
    if (!a || !state.track) return;
    if (a.paused) void a.play().catch(() => {});
    else a.pause();
  },
  /** Vai para uma fração (0–1) da faixa atual. */
  seek(fraction: number) {
    const a = audio;
    if (!a || !state.duration) return;
    a.currentTime = Math.max(0, Math.min(1, fraction)) * state.duration;
    emit({ time: a.currentTime });
  },
  setSpeed(speed: number) {
    if (audio) audio.playbackRate = speed;
    emit({ speed });
  },
  stop() {
    if (audio) {
      audio.pause();
      audio.removeAttribute("src");
      audio.load();
    }
    emit({ track: null, playing: false, time: 0, duration: 0 });
  },
};

export function usePlayer(): PlayerState {
  return useSyncExternalStore(
    (f) => {
      subs.add(f);
      return () => subs.delete(f);
    },
    () => state,
  );
}
