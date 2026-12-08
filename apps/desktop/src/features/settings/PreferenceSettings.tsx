// Preferências deste computador: notificações por tipo, prévia e som (L02); Enter envia e corretor (L04); tamanho
// da interface (L03); iniciar com o Windows (L10). Valem na hora.
import { useEffect, useRef, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import type { Preferences_Serialize as Preferences } from "../../lib/ipc/bindings";
import { usePreferences, TEXT_SIZE_OPTIONS, ZOOM_OPTIONS } from "../../lib/prefs";
import { ShortcutsDialog } from "../shortcuts/ShortcutsDialog";
import { setWallpaperImage, useWallpaperImage } from "../../lib/wallpaper";
import { Icon } from "../../ui/Icon";
import { errorText, langChoice, type LangChoice, setLangChoice, t } from "../../lib/i18n";

type BoolKey = { [K in keyof Preferences]: Preferences[K] extends boolean ? K : never }[keyof Preferences];

function Toggle({ label, hint, k, p, save, disabled = false }: { label: string; hint?: string; k: BoolKey; p: Preferences; save: (k: BoolKey, v: boolean) => void; disabled?: boolean }) {
  return (
    <label className={`flex items-center justify-between gap-3 ${disabled ? "opacity-50" : ""}`}>
      <span>
        <span className="block">{label}</span>
        {hint && <span className="text-xs text-muted">{hint}</span>}
      </span>
      <input type="checkbox" checked={p[k]} disabled={disabled} onChange={(e) => save(k, e.target.checked)} />
    </label>
  );
}

const card = "flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm";

/** Não perturbe (M08): por quanto tempo. */
const DND_OPTIONS: { label: string; ms: number | "tomorrow" | "always" }[] = [
  { label: t("1 hora"), ms: 3_600_000 },
  { label: t("8 horas"), ms: 8 * 3_600_000 },
  { label: t("Até amanhã às 8h"), ms: "tomorrow" },
  { label: t("Até eu desligar"), ms: "always" },
];

/** "22:00" ↔ minutos desde a meia-noite (o campo de hora do navegador). */
export function minutesToTime(m: number): string {
  const h = Math.floor(m / 60) % 24;
  return `${String(h).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
}

export function timeToMinutes(v: string): number | null {
  const r = /^(\d{1,2}):(\d{2})$/.exec(v);
  if (!r) return null;
  const h = Number(r[1]);
  const m = Number(r[2]);
  return h < 24 && m < 60 ? h * 60 + m : null;
}

function dndUntil(o: (typeof DND_OPTIONS)[number]["ms"]): number {
  if (o === "always") return -1;
  if (o === "tomorrow") {
    const d = new Date();
    d.setDate(d.getDate() + 1);
    d.setHours(8, 0, 0, 0);
    return d.getTime();
  }
  return Date.now() + o;
}

export function NotificationSettings() {
  const [p, save, error, saveAll] = useSaver();
  const until = p.dnd_until_ms ?? 0;
  const dndOn = until < 0 || until > Date.now();
  return (
    <div className={card}>
      <div className="flex items-center justify-between gap-3">
        <span>
          <span className="block">{t("Não perturbe")}</span>
          <span className="text-xs text-muted">
            {!dndOn
              ? t("Sem avisos de mensagens e chamadas por um tempo. O modo Foco do Windows também silencia.")
              : until < 0
                ? t("Ligado até você desligar.")
                : t("Ligado até {0}.", { 0: new Date(until).toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit" }) })}
          </span>
        </span>
        {dndOn ? (
          <button type="button" className="shrink-0 rounded-lg px-2 py-1 text-xs text-accent hover:bg-surface" onClick={() => saveAll({ ...p, dnd_until_ms: 0 })}>
            {t("Desligar")}
          </button>
        ) : (
          <select
            aria-label={t("Não perturbe por")}
            className="shrink-0 rounded-lg border border-border bg-surface px-2 py-1 text-xs"
            value=""
            onChange={(e) => {
              const o = DND_OPTIONS[Number(e.target.value)];
              if (o) saveAll({ ...p, dnd_until_ms: dndUntil(o.ms) });
            }}
          >
            <option value="" disabled>
              {t("Ligar…")}
            </option>
            {DND_OPTIONS.map((o, i) => (
              <option key={o.label} value={i}>
                {o.label}
              </option>
            ))}
          </select>
        )}
      </div>
      <Toggle
        label={t("Todo dia num horário")}
        hint={t("Conversas marcadas como exceção (no painel da conversa) avisam mesmo assim.")}
        k="dnd_schedule"
        p={p}
        save={save}
      />
      {p.dnd_schedule && (
        <div className="flex items-center justify-end gap-2 text-xs">
          <label className="flex items-center gap-1.5">
            {t("Das")}
            <input
              type="time"
              className="rounded-lg border border-border bg-surface px-2 py-1"
              value={minutesToTime(p.dnd_from ?? 1320)}
              onChange={(e) => {
                const m = timeToMinutes(e.target.value);
                if (m != null) saveAll({ ...p, dnd_from: m });
              }}
            />
          </label>
          <label className="flex items-center gap-1.5">
            {t("às")}
            <input
              type="time"
              className="rounded-lg border border-border bg-surface px-2 py-1"
              value={minutesToTime(p.dnd_to ?? 420)}
              onChange={(e) => {
                const m = timeToMinutes(e.target.value);
                if (m != null) saveAll({ ...p, dnd_to: m });
              }}
            />
          </label>
        </div>
      )}
      <Toggle label={t("Conversas individuais")} k="notify_messages" p={p} save={save} />
      <Toggle label={t("Grupos")} hint={t("Menções a você avisam mesmo com o grupo silenciado.")} k="notify_groups" p={p} save={save} />
      <Toggle label={t("Chamadas")} hint={t("A janela da chamada aparece de qualquer jeito.")} k="notify_calls" p={p} save={save} />
      <Toggle label={t("Mostrar o texto da mensagem")} k="notify_preview" p={p} save={save} />
      <Toggle label={t("Som")} k="notify_sound" p={p} save={save} />
      {p.notify_sound && (
        <label className="flex items-center justify-between gap-3">
          <span>{t("Qual som")}</span>
          <select
            className="shrink-0 rounded-lg border border-border bg-surface px-2 py-1 text-xs"
            value={p.notify_tone}
            onChange={(e) => saveAll({ ...p, notify_tone: e.target.value })}
          >
            {TONES.map((o) => (
              <option key={o.id} value={o.id}>
                {o.label}
              </option>
            ))}
          </select>
        </label>
      )}
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}

/** Sons de aviso do Windows (apps fora da Microsoft Store não podem usar um arquivo de som próprio). */
const TONES: { id: string; label: string }[] = [
  { id: "default", label: t("Padrão do Windows") },
  { id: "im", label: t("Mensagem instantânea") },
  { id: "mail", label: t("E-mail") },
  { id: "reminder", label: t("Lembrete") },
  { id: "sms", label: t("SMS") },
];

const WALLPAPERS: { id: string; label: string }[] = [
  { id: "default", label: t("Desenhos (padrão)") },
  { id: "plain", label: t("Liso") },
  { id: "sage", label: t("Sálvia") },
  { id: "sand", label: t("Areia") },
  { id: "sky", label: t("Céu") },
  { id: "rose", label: t("Rosa") },
  { id: "slate", label: t("Ardósia") },
];

/** Teste de microfone e câmera: prévia da câmera e o nível do microfone, sem gravar nada. */
function DeviceTest() {
  const [on, setOn] = useState(false);
  const [level, setLevel] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const video = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    if (!on) return;
    let stream: MediaStream | null = null;
    let ctx: AudioContext | null = null;
    let raf = 0;
    let alive = true;
    setError(null);
    void navigator.mediaDevices
      .getUserMedia({ audio: true, video: true })
      .catch(() => navigator.mediaDevices.getUserMedia({ audio: true }))
      .then((s) => {
        if (!alive) return s.getTracks().forEach((tr) => tr.stop());
        stream = s;
        if (video.current && s.getVideoTracks().length > 0) {
          video.current.srcObject = s;
          void video.current.play().catch(() => {});
        }
        ctx = new AudioContext();
        const an = ctx.createAnalyser();
        an.fftSize = 512;
        ctx.createMediaStreamSource(s).connect(an);
        const buf = new Uint8Array(an.fftSize);
        const tick = () => {
          an.getByteTimeDomainData(buf);
          let peak = 0;
          for (const b of buf) peak = Math.max(peak, Math.abs(b - 128));
          setLevel(Math.min(1, peak / 100));
          raf = requestAnimationFrame(tick);
        };
        tick();
      })
      .catch((e: unknown) => alive && setError(String(e).includes("NotAllowed") ? t("Sem acesso ao microfone ou à câmera.") : errorText(e)));
    return () => {
      alive = false;
      cancelAnimationFrame(raf);
      stream?.getTracks().forEach((tr) => tr.stop());
      void ctx?.close();
    };
  }, [on]);
  return (
    <div className="flex flex-col gap-2">
      <button type="button" className="self-start rounded-lg px-2 py-1 text-xs hover:bg-surface" onClick={() => setOn((v) => !v)}>
        {on ? t("Parar o teste de microfone e câmera") : t("Testar microfone e câmera")}
      </button>
      {on && (
        <div className="flex items-center gap-3">
          <video ref={video} muted playsInline className="h-24 w-32 -scale-x-100 rounded-lg bg-black object-cover" />
          <div className="flex flex-1 flex-col gap-1">
            <span className="text-xs text-muted">{t("Fale algo: a barra mostra o microfone.")}</span>
            <div className="h-2 overflow-hidden rounded-full bg-surface" role="meter" aria-label={t("Nível do microfone")} aria-valuenow={Math.round(level * 100)} aria-valuemin={0} aria-valuemax={100}>
              <div className="h-2 rounded-full bg-accent transition-[width] duration-75" style={{ width: `${Math.round(level * 100)}%` }} />
            </div>
          </div>
        </div>
      )}
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}

export function ChatSettings() {
  const [p, save, error, saveAll] = useSaver();
  const [keys, setKeys] = useState(false);
  const wallImage = useWallpaperImage();
  const wallFile = useRef<HTMLInputElement>(null);
  return (
    <div className={card}>
      {keys && <ShortcutsDialog onClose={() => setKeys(false)} />}
      <Toggle
        label={t("Modo discreto")}
        hint={t("Borra a lista de conversas, as prévias e as mensagens até você passar o mouse. Atalho: Ctrl+Shift+D.")}
        k="discreet"
        p={p}
        save={save}
      />
      <Toggle
        label={t("Modo apresentação ao compartilhar a tela")}
        hint={t("Numa chamada, enquanto você compartilha a tela, os avisos saem sem o texto e o modo discreto liga. Para apresentar em outro programa, ligue pela bandeja ou com Ctrl+Shift+A.")}
        k="presentation_auto"
        p={p}
        save={save}
      />
      <label className="flex items-center justify-between gap-3">
        <span className="flex flex-col">
          <span>{t("Esconder o Ponte em capturas de tela")}</span>
          <span className="text-xs text-muted">{t("Prints, gravações e compartilhamentos de tela mostram a janela do Ponte vazia.")}</span>
        </span>
        <select className="rounded-lg bg-surface px-2 py-1.5" value={p.capture_guard} onChange={(e) => saveAll({ ...p, capture_guard: e.target.value })}>
          <option value="never">{t("Nunca")}</option>
          <option value="presenting">{t("No modo apresentação")}</option>
          <option value="always">{t("Sempre")}</option>
        </select>
      </label>
      <Toggle label={t("Enter envia a mensagem")} hint={p.enter_sends ? t("Shift+Enter quebra a linha.") : t("Ctrl+Enter envia; Enter quebra a linha.")} k="enter_sends" p={p} save={save} />
      <Toggle label={t("Corretor ortográfico")} k="spellcheck" p={p} save={save} />
      <Toggle label={t("Trocar texto por emoji")} hint={t("Ao digitar, \":)\" e espaço vira 🙂.")} k="emoji_replace" p={p} save={save} />
      <div className="flex items-center justify-between gap-3">
        <span>{t("Papel de parede")}</span>
        <div className="flex gap-1.5" role="radiogroup" aria-label={t("Papel de parede")}>
          {WALLPAPERS.map((w) => (
            <button
              key={w.id}
              type="button"
              role="radio"
              aria-checked={p.wallpaper === w.id}
              aria-label={w.label}
              title={w.label}
              data-wallpaper={w.id}
              className={`wallpaper-swatch relative h-7 w-7 overflow-hidden rounded-full border-2 ${w.id === "default" || w.id === "plain" ? "bg-chat" : ""} ${p.wallpaper === w.id ? "border-accent" : "border-border"}`}
              onClick={() => saveAll({ ...p, wallpaper: w.id })}
            />
          ))}
          <button
            type="button"
            role="radio"
            aria-checked={p.wallpaper === "custom"}
            aria-label={t("Foto própria")}
            title={wallImage ? t("Foto própria (clique de novo para trocar)") : t("Escolher uma foto")}
            className={`relative flex h-7 w-7 items-center justify-center overflow-hidden rounded-full border-2 bg-surface-2 bg-cover bg-center text-muted ${p.wallpaper === "custom" ? "border-accent" : "border-border"}`}
            style={wallImage ? { backgroundImage: `url(${wallImage})` } : undefined}
            onClick={() => (wallImage && p.wallpaper !== "custom" ? saveAll({ ...p, wallpaper: "custom" }) : wallFile.current?.click())}
          >
            {!wallImage && <Icon name="plus" size={14} />}
          </button>
          <input
            ref={wallFile}
            type="file"
            accept="image/jpeg,image/png,image/webp"
            className="hidden"
            onChange={(e) => {
              const f = e.target.files?.[0];
              e.target.value = "";
              if (!f) return;
              void setWallpaperImage(f).then((ok) => ok && saveAll({ ...p, wallpaper: "custom" }));
            }}
          />
        </div>
      </div>
      <span className="pt-1 text-xs font-semibold uppercase tracking-wide text-muted">{t("Baixar sozinho")}</span>
      <Toggle label={t("Fotos")} k="auto_photos" p={p} save={save} />
      <Toggle label={t("Áudios")} k="auto_audio" p={p} save={save} />
      <Toggle label={t("Vídeos")} hint={t("Até 16 MB.")} k="auto_video" p={p} save={save} />
      <Toggle label={t("Documentos")} hint={t("Até 8 MB.")} k="auto_documents" p={p} save={save} />
      <Toggle
        label={t("Modo bateria")}
        hint={t("Com o notebook fora da tomada, não baixa vídeos e documentos sozinho e desliga as animações.")}
        k="battery_saver"
        p={p}
        save={save}
      />
      <DeviceTest />
      <button type="button" className="self-start rounded-lg px-2 py-1 text-xs hover:bg-surface" onClick={() => setKeys(true)}>
        {t("Ver atalhos de teclado (Ctrl+/)")}
      </button>
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}

/** Idioma da interface (L07): trocar recarrega a janela. */
export function LanguageSetting() {
  const [choice, setChoice] = useState<LangChoice>(langChoice());
  return (
    <label className="flex items-center justify-between gap-3 rounded-xl bg-surface-2 p-3 text-sm">
      <span>{t("Idioma")}</span>
      <select
        className="rounded-lg bg-surface px-2 py-1.5"
        value={choice}
        onChange={(e) => {
          const c = e.target.value as LangChoice;
          setChoice(c);
          setLangChoice(c);
        }}
      >
        <option value="system">{t("Seguir o Windows")}</option>
        <option value="pt-BR">Português (Brasil)</option>
        <option value="en">English</option>
      </select>
    </label>
  );
}

export function ZoomSetting() {
  const [p, , error, saveAll] = useSaver();
  return (
    <label className="flex items-center justify-between gap-3 rounded-xl bg-surface-2 p-3 text-sm">
      <span>{t("Tamanho da interface")}</span>
      <select className="rounded-lg bg-surface px-2 py-1.5" value={p.zoom} onChange={(e) => saveAll({ ...p, zoom: Number(e.target.value) })}>
        {ZOOM_OPTIONS.map((z) => (
          <option key={z} value={z}>
            {z}%
          </option>
        ))}
      </select>
      {error && <span className="text-xs text-danger">{error}</span>}
    </label>
  );
}

/** Tamanho do texto das mensagens, sem mexer no resto da interface. */
export function TextSizeSetting() {
  const [p, , error, saveAll] = useSaver();
  return (
    <label className="flex items-center justify-between gap-3 rounded-xl bg-surface-2 p-3 text-sm">
      <span>
        <span className="block">{t("Tamanho do texto das mensagens")}</span>
        <span className="text-xs text-muted">{t("Só a letra das conversas; o resto da interface continua igual.")}</span>
      </span>
      <select className="rounded-lg bg-surface px-2 py-1.5" value={p.text_size} onChange={(e) => saveAll({ ...p, text_size: Number(e.target.value) })}>
        {TEXT_SIZE_OPTIONS.map((z) => (
          <option key={z} value={z}>
            {z === 100 ? t("Padrão") : `${z}%`}
          </option>
        ))}
      </select>
      {error && <span className="text-xs text-danger">{error}</span>}
    </label>
  );
}

/** "Enviar para" do Windows (M06): o atalho do Ponte na pasta do usuário. */
function SendToSetting() {
  const [on, setOn] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void commands
      .sendToEnabled()
      .then(setOn)
      .catch(() => setOn(false));
  }, []);
  return (
    <>
      <label className="flex items-center justify-between gap-3">
        <span>
          <span className="block">{t("Mostrar no \"Enviar para\" do Windows")}</span>
          <span className="text-xs text-muted">{t("Clique com o botão direito num arquivo → Enviar para → Ponte Messenger.")}</span>
        </span>
        <input
          type="checkbox"
          checked={on ?? false}
          disabled={on == null}
          onChange={(e) => {
            const v = e.target.checked;
            setError(null);
            void commands
              .setSendTo(v)
              .then(() => setOn(v))
              .catch((err: unknown) => setError(errorText(err)));
          }}
        />
      </label>
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </>
  );
}

export function StartupSettings() {
  const [p, save, error] = useSaver();
  return (
    <div className={card}>
      <Toggle label={t("Abrir com o Windows")} k="start_with_windows" p={p} save={save} />
      <SendToSetting />
      <Toggle label={t("Atalho global Ctrl+Alt+P")} hint={t("Traz o Ponte para a frente de qualquer lugar, mesmo na bandeja.")} k="global_shortcut" p={p} save={save} />
      <Toggle label={t("Procurar atualizações sozinho")} hint={t("Ao abrir e a cada 6 horas; nada é instalado sem você pedir.")} k="auto_update" p={p} save={save} />
      <Toggle label={t("Abrir só na bandeja")} hint={t("Ao abrir com o Windows, a janela fica fechada até clicar no ícone.")} k="start_minimized" p={p} save={save} disabled={!p.start_with_windows} />
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
    </div>
  );
}

function useSaver(): [Preferences, (k: BoolKey, v: boolean) => void, string | null, (p: Preferences) => void] {
  const [p, saveP] = usePreferences();
  const [error, setError] = useState<string | null>(null);
  const saveAll = (next: Preferences) => {
    setError(null);
    void saveP(next).catch((e: unknown) => setError(errorText(e)));
  };
  return [p, (k, v) => saveAll({ ...p, [k]: v }), error, saveAll];
}
