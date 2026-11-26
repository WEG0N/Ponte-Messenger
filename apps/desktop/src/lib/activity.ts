// "Digitando…" / "gravando áudio…" (C14): estado efêmero por conversa, alimentado pelo evento do núcleo.
// Some sozinho depois de 25 s sem novidade, como no app oficial, mesmo se o aviso de "parou" se perder.
import { useSyncExternalStore } from "react";
import { events, type Activity } from "./ipc/bindings";
import { t } from "./i18n";

export type ChatActivity = { activity: Exclude<Activity, "idle">; sender: string | null; until: number };

const TTL_MS = 25_000;
const state = new Map<string, ChatActivity>();
const subs = new Set<() => void>();
let version = 0;
let started = false;

function changed() {
  version++;
  subs.forEach((f) => f());
}

/** Aplica um aviso de atividade (exportado para testes). */
export function applyActivity(chat: string, activity: Activity, sender: string | null, now = Date.now()) {
  if (activity === "idle") {
    if (state.delete(chat)) changed();
  } else {
    state.set(chat, { activity, sender, until: now + TTL_MS });
    changed();
  }
}

/** Remove o que expirou (exportado para testes). */
export function pruneActivity(now = Date.now()) {
  let any = false;
  for (const [k, v] of state) {
    if (v.until <= now) {
      state.delete(k);
      any = true;
    }
  }
  if (any) changed();
}

export function activityOf(chat: string): ChatActivity | null {
  return state.get(chat) ?? null;
}

function start() {
  if (started) return;
  started = true;
  void events.activityEvent.listen((e) => applyActivity(e.payload.chat, e.payload.activity, e.payload.sender ?? null));
  setInterval(() => pruneActivity(), 3_000);
}

function subscribe(f: () => void) {
  start();
  subs.add(f);
  return () => {
    subs.delete(f);
  };
}

/** Atividade atual da conversa, ou `null`. */
export function useActivity(chat: string): ChatActivity | null {
  useSyncExternalStore(subscribe, () => version);
  return activityOf(chat);
}

export function activityLabel(a: ChatActivity): string {
  return a.activity === "recording" ? t("gravando áudio…") : t("digitando…");
}
