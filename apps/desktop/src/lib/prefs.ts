// Preferências deste computador (L02–L04, L10): carregadas uma vez, atualizadas pelo `PreferencesEvent`. O zoom é
// aplicado na raiz; o compositor lê "Enter envia" e o corretor. A regra do Enter não tem IO (testada em prefs.test.ts).
import { useEffect, useState } from "react";
import { commands, events, type Preferences_Serialize as Preferences } from "./ipc/bindings";

export const DEFAULT_PREFS: Preferences = {
  notify_messages: true,
  notify_groups: true,
  notify_calls: true,
  notify_preview: true,
  notify_sound: true,
  enter_sends: true,
  spellcheck: true,
  zoom: 100,
  start_with_windows: false,
  start_minimized: true,
  auto_update: true,
  dnd_until_ms: 0,
  dnd_schedule: false,
  dnd_from: 22 * 60,
  dnd_to: 7 * 60,
  global_shortcut: false,
  emoji_replace: true,
  wallpaper: "default",
  auto_photos: true,
  auto_audio: false,
  auto_video: false,
  auto_documents: false,
  notify_tone: "default",
  quiet_everyone: [],
  discreet: false,
  noise_suppression: true,
  background_blur: false,
  text_size: 100,
  presentation_auto: true,
  capture_guard: "presenting",
  battery_saver: true,
};

export const ZOOM_OPTIONS = [80, 90, 100, 110, 125, 150] as const;
/** Tamanho do texto das mensagens (%), separado do tamanho da interface. */
export const TEXT_SIZE_OPTIONS = [90, 100, 115, 130, 150] as const;

let current: Preferences = DEFAULT_PREFS;
const listeners = new Set<(p: Preferences) => void>();
let started = false;

function publish(p: Preferences) {
  current = p;
  applyZoom(p.zoom);
  // Texto das mensagens e do campo de escrever: só a letra muda, o resto da interface fica igual.
  document.documentElement.style.setProperty("--msg-scale", String((p.text_size ?? 100) / 100));
  applyDiscreet();
  applySaving();
  for (const l of listeners) l(p);
}

// Modo apresentação (0.1.14): liga o discreto enquanto vale, sem mexer na preferência.
let presenting = false;
/** Modo discreto: o CSS borra lista, prévias e mensagens até passar o mouse. */
function applyDiscreet() {
  document.documentElement.toggleAttribute("data-discreet", !!current.discreet || presenting);
  document.documentElement.toggleAttribute("data-presenting", presenting);
}

// Modo bateria (0.1.14): o Windows diz se está na bateria; conferido a cada 30 s (custo de uma chamada simples).
let battery = false;
/** Economizando agora: modo bateria ligado e notebook fora da tomada. */
export function saving(p: Preferences = current): boolean {
  return !!p.battery_saver && battery;
}
function applySaving() {
  document.documentElement.toggleAttribute("data-saving", saving());
}
function checkBattery() {
  void commands
    .onBattery()
    .then((b) => {
      if (b === battery) return;
      battery = b;
      applySaving();
      for (const l of listeners) l({ ...current });
    })
    .catch(() => {});
}

function start() {
  if (started) return;
  started = true;
  checkBattery();
  window.setInterval(checkBattery, 30_000);
  void commands.getPreferences().then((p) => publish(p as Preferences)).catch(() => {});
  void events.preferencesEvent.listen((e) => publish(e.payload as Preferences));
  const present = (on: boolean) => {
    presenting = on;
    applyDiscreet();
  };
  void commands.presentationState().then(present).catch(() => {});
  void events.presentationEvent.listen((e) => present(e.payload));
}

/** Tamanho da interface. */
export function applyZoom(percent: number) {
  document.documentElement.style.setProperty("zoom", String(percent / 100));
}

export function usePreferences(): [Preferences, (p: Preferences) => Promise<void>] {
  const [p, setP] = useState(current);
  useEffect(() => {
    start();
    listeners.add(setP);
    setP(current);
    return () => {
      listeners.delete(setP);
    };
  }, []);
  const save = async (next: Preferences) => {
    publish(next);
    await commands.setPreferences(next);
  };
  return [p, save];
}

/** A tecla envia? Com "Enter envia": Enter (sem Shift); sem: Ctrl+Enter. */
export function sendsOnKey(enterSends: boolean, e: { key: string; shiftKey: boolean; ctrlKey: boolean; composing: boolean }): boolean {
  if (e.key !== "Enter" || e.composing) return false;
  return enterSends ? !e.shiftKey && !e.ctrlKey : e.ctrlKey;
}
