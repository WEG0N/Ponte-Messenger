// Interface do Ponte. Regra do projeto: nenhum botão sem função — cada um chama uma ação real do núcleo.
import { lazy, StrictMode, Suspense, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import "./styles/emoji-font.css";
import "./styles/app.css";
import { checkEmojiFont } from "./lib/emojiFont";
import { commands, events, type AppStatus, type ChatSummary, type ConnectionState } from "./lib/ipc/bindings";
import { connectionLabel, formatDuration } from "./lib/status";
import { useAppearance } from "./lib/theme";
import { usePreferences } from "./lib/prefs";
import { useLock } from "./lib/lock";
import { LockScreen } from "./features/lock/LockScreen";
import { UpdateBanner } from "./features/update/Update";
import { WhatsNew } from "./features/update/WhatsNew";
import { ShortcutsDialog } from "./features/shortcuts/ShortcutsDialog";
import { QuickSwitcher } from "./features/chats/QuickSwitcher";
import { CrashBanner } from "./features/settings/ReportProblem";
import { ChatWindow, popoutChat } from "./features/chats/ChatWindow";
import { popoutVideo, VideoWindow } from "./features/chats/VideoWindow";
import { NowPlaying } from "./features/chats/NowPlaying";
import { runSnapshots } from "./lib/snapshots";
import { actionFor, chatOrder, listedChat, neighbor, nextZoom } from "./lib/shortcuts";
import { ZOOM_OPTIONS } from "./lib/prefs";
import { isMuted } from "./lib/format";
import { Pairing } from "./features/pairing/Pairing";
import { ChatList } from "./features/chats/ChatList";
import { Conversation, type PrivateReply } from "./features/chats/Conversation";
import { ShareDialog } from "./features/chats/ShareDialog";
import type { StatusTarget } from "./features/status/StatusList";
import { CallOverlay } from "./features/calls/CallOverlay";
import { AppearancePicker } from "./features/settings/AppearancePicker";
import { UndoToasts } from "./ui/UndoToasts";
import { ConnectionBanner } from "./ui/ConnectionBanner";
import { Tips } from "./features/onboarding/Tips";

// Telas que não aparecem na abertura: carregam só quando abertas (a 1ª pintura lê menos código).
const StatusList = lazy(() => import("./features/status/StatusList").then((m) => ({ default: m.StatusList })));
const StatusMain = lazy(() => import("./features/status/StatusMain").then((m) => ({ default: m.StatusMain })));
const CommunityList = lazy(() => import("./features/communities/Communities").then((m) => ({ default: m.CommunityList })));
const CommunityPage = lazy(() => import("./features/communities/Communities").then((m) => ({ default: m.CommunityPage })));
const CallHistory = lazy(() => import("./features/calls/CallHistory").then((m) => ({ default: m.CallHistory })));
const Contacts = lazy(() => import("./features/chats/Contacts").then((m) => ({ default: m.Contacts })));
const Settings = lazy(() => import("./features/settings/Settings").then((m) => ({ default: m.Settings })));
import { BrandMark } from "./ui/Brand";
import { Avatar } from "./features/chats/Avatar";
import { Icon, type IconName } from "./ui/Icon";
import { TitleBar } from "./ui/TitleBar";
import { currentLang, errorText, setLangChoice, t, type Lang } from "./lib/i18n";

const toneClass = { ok: "bg-ok", warn: "bg-warn", danger: "bg-danger", muted: "bg-muted" } as const;

/** Telas de estado fora da área de trabalho (vinculação, sessão encerrada etc.): cartão centralizado. */
function Centered({ children, simulated = false }: { children: React.ReactNode; simulated?: boolean }) {
  return (
    <main className="flex h-full flex-col items-center justify-center gap-6 overflow-y-auto bg-bg p-6">
      {simulated && (
        <p className="m-0 flex items-center gap-2 rounded-full bg-warn/15 px-3 py-1 text-xs text-warn" role="status">
          <Icon name="info" size={14} />
          {t("Motor simulado: nada vai para o WhatsApp.")}
        </p>
      )}
      <div className="flex items-center gap-3">
        <BrandMark size={40} />
        <span className="text-2xl font-semibold tracking-tight">{t("Ponte Messenger")}</span>
      </div>
      {children}
      <p className="m-0 max-w-md text-center text-xs text-muted">
        {t("Cliente independente. Não é um produto oficial do WhatsApp nem da Meta.")}
      </p>
    </main>
  );
}

function Notice({ icon, title, children }: { icon: IconName; title: string; children: React.ReactNode }) {
  return (
    <section className="flex w-full max-w-lg flex-col gap-3 rounded-card border border-border bg-surface p-6 shadow-sm" role="alert">
      <div className="flex items-center gap-3">
        <span className="flex h-10 w-10 items-center justify-center rounded-full bg-accent-soft text-accent">
          <Icon name={icon} />
        </span>
        <h2 className="m-0 text-lg font-semibold">{title}</h2>
      </div>
      <div className="text-sm leading-relaxed text-muted">{children}</div>
    </section>
  );
}

function RestartButton({ label }: { label: string }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function restart() {
    setBusy(true);
    setError(null);
    try {
      await commands.restartEngine();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <button
        type="button"
        className="mt-2 rounded-xl bg-accent px-4 py-2 font-medium text-on-accent hover:bg-accent-strong disabled:opacity-60"
        onClick={() => void restart()}
        disabled={busy}
      >
        {busy ? t("Reconectando…") : label}
      </button>
      {error && <p className="text-danger">{error}</p>}
    </>
  );
}

function StateScreen({ status }: { status: AppStatus }) {
  const c = status.connection;
  switch (c.kind) {
    case "not_linked":
    case "pairing":
      return <Pairing deviceName={status.device_name} />;
    case "logged_out":
      return (
        <Notice icon="logout" title={t("Conta desvinculada")}>
          {t("A chave e o banco locais foram apagados. Preparando uma nova vinculação…")}
        </Notice>
      );
    case "replaced":
      return (
        <Notice icon="info" title={t("Sessão aberta em outro lugar")}>
          <p className="mt-0">
            {t("Esta conta foi aberta em outra janela ou outro computador com as mesmas credenciais, e o Ponte Messenger parou de reconectar para não disputar a sessão.")}
          </p>
          <RestartButton label={t("Usar aqui")} />
        </Notice>
      );
    case "client_outdated":
      return (
        <Notice icon="alert" title={t("Versão do Ponte Messenger recusada")}>
          {t("O WhatsApp não aceita mais esta versão do cliente. É preciso atualizar o Ponte Messenger; enquanto isso, nenhuma tentativa de conexão é feita.")}
        </Notice>
      );
    case "temporarily_banned":
      return (
        <Notice icon="alert" title={t("Conta restrita temporariamente")}>
          {t("O WhatsApp restringiu esta conta")}
          {c.retry_in_secs != null ? t(" por {0}", { 0: formatDuration(c.retry_in_secs) }) : ""}{t(". O Ponte Messenger não vai insistir na conexão durante esse período.")}
        </Notice>
      );
    default:
      return null;
  }
}

/** Idioma na primeira abertura. Cada idioma aparece com o próprio nome; escolher recarrega a janela já nele. */
function LanguageChoice() {
  const now = currentLang();
  const options: [Lang, string][] = [
    ["pt-BR", "Português (Brasil)"],
    ["en", "English"],
  ];
  return (
    <div className="flex flex-col gap-2">
      <span className="text-sm font-medium">{t("Idioma")}</span>
      <div role="radiogroup" aria-label={t("Idioma")} className="grid grid-cols-2 gap-2">
        {options.map(([l, name]) => (
          <button
            key={l}
            type="button"
            role="radio"
            aria-checked={now === l}
            lang={l}
            className={`rounded-xl border-2 px-3 py-2 text-sm ${now === l ? "border-accent bg-accent-soft font-semibold" : "border-border hover:bg-surface-2"}`}
            onClick={() => now !== l && setLangChoice(l)}
          >
            {name}
          </button>
        ))}
      </div>
    </div>
  );
}

/** Primeira abertura: idioma e aparência, com prévia ao vivo. Dá para mudar depois em Configurações. */
function Welcome({ appearance, onDone }: { appearance: ReturnType<typeof useAppearance>; onDone: () => void }) {
  const [value, save, preview] = appearance;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function confirm() {
    setBusy(true);
    try {
      await save(value);
      onDone();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }
  return (
    <section className="flex w-full max-w-md flex-col gap-5 rounded-3xl border border-border bg-surface p-8 shadow-sm">
      <div>
        <h2 className="m-0 text-2xl font-semibold tracking-tight">{t("Boas-vindas")}</h2>
        <p className="m-0 mt-1 text-sm text-muted">{t("Escolha como o app vai ficar. Dá para mudar depois em Configurações.")}</p>
      </div>
      <LanguageChoice />
      <AppearancePicker value={value} onChange={preview} />
      <div className="flex gap-3 rounded-xl border border-warn/40 bg-warn/10 p-3 text-xs leading-relaxed">
        <span className="text-warn">
          <Icon name="alert" size={18} />
        </span>
        <p className="m-0">
          {t("O Ponte Messenger é um cliente independente, não oficial. Os termos do WhatsApp não permitem clientes de terceiros, e o WhatsApp pode restringir ou banir contas que os usam. O app se comporta como uma pessoa usaria (sem envio em massa nem automação), mas o risco não pode ser eliminado. Evite usar com uma conta essencial para o seu trabalho.")}
        </p>
      </div>
      {error && <p className="m-0 text-sm text-danger">{error}</p>}
      <button
        type="button"
        className="rounded-xl bg-accent px-4 py-2.5 font-medium text-on-accent hover:bg-accent-strong disabled:opacity-60"
        disabled={busy}
        onClick={() => void confirm()}
      >
        {t("Entendi, continuar")}
      </button>
    </section>
  );
}

type Pane = "chats" | "status" | "calls" | "communities" | "contacts" | "settings";

function RailButton({ icon, label, active, onClick, count, dot }: { icon: IconName; label: string; active: boolean; onClick: () => void; count?: number; dot?: boolean }) {
  // Contador de não lidas ou ponto de novidade no canto do ícone (0.1.14), como no app oficial.
  const full = count && count > 0 ? `${label} (${count})` : dot ? `${label} (${t("novidades")})` : label;
  return (
    <button
      type="button"
      aria-label={full}
      title={full}
      aria-current={active ? "page" : undefined}
      className={`relative flex h-12 w-12 items-center justify-center rounded-xl transition-colors ${
        active ? "bg-rail-active-bg text-rail-active" : "text-rail-fg hover:bg-rail-active-bg/60 hover:text-rail-active"
      }`}
      onClick={onClick}
    >
      <Icon name={icon} size={26} />
      {count != null && count > 0 && (
        <span className="absolute right-0.5 top-0.5 min-w-[18px] rounded-full bg-accent px-1 text-center text-[11px] font-semibold leading-[18px] text-on-accent ring-2 ring-rail" aria-hidden>
          {count > 99 ? "99+" : count}
        </span>
      )}
      {!count && dot && <span className="absolute right-1.5 top-1.5 h-2.5 w-2.5 rounded-full bg-accent ring-2 ring-rail" aria-hidden />}
    </button>
  );
}

/** Contadores da barra lateral: conversas não lidas e status ainda não vistos. Atualiza com as conversas. */
function useRailBadges(): { unread: number; status: boolean } {
  const [b, setB] = useState({ unread: 0, status: false });
  useEffect(() => {
    let timer: number | undefined;
    const load = () => {
      void Promise.all([
        commands.listChats("all", null, 1, null).then((d) => (d as { unread_chats: number }).unread_chats).catch(() => 0),
        commands
          .statusOverview()
          .then((o) => (o as { people: { all_viewed: boolean; muted: boolean }[] }).people.some((p) => !p.all_viewed && !p.muted))
          .catch(() => false),
      ]).then(([unread, status]) => setB({ unread, status }));
    };
    load();
    // Muitas mudanças seguidas (sincronização) viram uma leitura só.
    const un = events.chatsChangedEvent.listen(() => {
      window.clearTimeout(timer);
      timer = window.setTimeout(load, 400);
    });
    return () => {
      window.clearTimeout(timer);
      void un.then((f) => f());
    };
  }, []);
  return b;
}

/** Sua foto no pé da barra lateral (0.1.14): abre o perfil. Sem conexão, as iniciais. */
function RailProfile({ connected, onOpen }: { connected: boolean; onOpen: () => void }) {
  const [me, setMe] = useState<{ jid: string; name: string } | null>(null);
  useEffect(() => {
    if (!connected || me) return;
    void commands
      .ownProfile()
      .then((p) => setMe({ jid: p.jid, name: p.name }))
      .catch(() => {});
  }, [connected, me]);
  if (!me) return null;
  return (
    <button type="button" aria-label={t("Perfil")} title={t("Perfil")} className="mt-1 rounded-full ring-rail-active-bg transition hover:ring-4" onClick={onOpen}>
      <Avatar id={me.jid} name={me.name} size={34} />
    </button>
  );
}

function EmptyMain({ status }: { status: AppStatus }) {
  const label = connectionLabel(status.connection);
  return (
    <div className="flex h-full flex-col items-center justify-center gap-4 bg-chat p-8 text-center">
      <BrandMark size={64} />
      <div>
        <p className="m-0 text-xl font-semibold">{t("Ponte Messenger")}</p>
        <p className="m-0 mt-1 text-sm text-muted">{t("Escolha uma conversa para começar.")}</p>
      </div>
      <p className="m-0 inline-flex items-center gap-2 rounded-full bg-surface px-3 py-1 text-xs text-muted">
        <span className={`h-2 w-2 rounded-full ${toneClass[label.tone]}`} aria-hidden />
        {label.text}
      </p>
      <p className="m-0 mt-6 inline-flex items-center gap-1.5 text-xs text-muted">
        <Icon name="lock" size={14} />
        {t("Mensagens com criptografia de ponta a ponta. Banco local cifrado.")}
      </p>
      <Tips />
    </div>
  );
}

function Workspace({
  status,
  appearance,
}: {
  status: AppStatus;
  appearance: ReturnType<typeof useAppearance>;
}) {
  const [pane, setPane] = useState<Pane>("chats");
  // Configurações abertas pela foto na barra lateral começam no perfil.
  const [settingsStart, setSettingsStart] = useState<"profile" | null>(null);
  const [settingsKey, setSettingsKey] = useState(0);
  const badges = useRailBadges();
  const [statusTarget, setStatusTarget] = useState<StatusTarget | null>(null);
  const [community, setCommunity] = useState<string | null>(null);
  // "Enviar para" do Windows (M06): arquivos esperando a escolha da conversa.
  const [shared, setShared] = useState<string[] | null>(null);
  useEffect(() => {
    const take = () =>
      void commands
        .takeSharedFiles()
        .then((p) => p.length > 0 && setShared(p))
        .catch(() => {});
    take();
    const un = events.sharedFilesEvent.listen(() => take());
    return () => {
      void un.then((f) => f());
    };
  }, []);

  // Clique num aviso do Windows: abre a conversa (também quando a janela acabou de abrir por causa dele).
  useEffect(() => {
    void commands.takePendingOpen().then((j) => j && void openByJid(j));
    const un = events.openChatEvent.listen((e) => {
      void commands.takePendingOpen();
      void openByJid(e.payload.jid);
    });
    return () => {
      void un.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Presença como o WhatsApp Web: "online" com a janela em uso; "indisponível" ao sair dela.
  useEffect(() => {
    let timer: number | undefined;
    const set = (on: boolean) => void commands.setPresence(on).catch(() => {});
    const focus = () => {
      window.clearTimeout(timer);
      set(true);
    };
    const blur = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => set(false), 3_000);
    };
    if (document.hasFocus()) set(true);
    window.addEventListener("focus", focus);
    window.addEventListener("blur", blur);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", focus);
      window.removeEventListener("blur", blur);
    };
  }, []);
  const [open, setOpen] = useState<ChatSummary | null>(null);
  // Resposta em particular (C04): a conversa com a pessoa abre já citando a mensagem do grupo.
  const [privateReply, setPrivateReply] = useState<{ to: string; reply: PrivateReply } | null>(null);
  const [help, setHelp] = useState(false);
  const [switcher, setSwitcher] = useState(false);
  const [prefs, savePrefs] = usePreferences();
  const label = connectionLabel(status.connection);

  // Atalhos de teclado (L08).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const a = actionFor(e);
      if (!a) return;
      e.preventDefault();
      const current = open?.jid ?? null;
      const chat = current ? listedChat(current) : undefined;
      const act = (action: Parameters<typeof commands.chatAction>[1]) => {
        if (current) void commands.chatAction(current, action).catch(() => {});
      };
      switch (a) {
        case "pane-chats":
          return setPane("chats");
        case "pane-status":
          return setPane("status");
        case "pane-calls":
          return setPane("calls");
        case "pane-communities":
          return setPane("communities");
        case "pane-contacts":
        case "new-chat":
          return setPane("contacts");
        case "settings":
          return setPane("settings");
        case "search":
          setPane("chats");
          requestAnimationFrame(() => document.getElementById("busca-conversas")?.focus());
          return;
        case "next-chat":
        case "prev-chat": {
          const j = neighbor(chatOrder(), current, a === "next-chat" ? 1 : -1);
          if (j) void openByJid(j);
          return;
        }
        case "archive":
          return chat && act({ kind: "archive", archived: !chat.archived });
        case "pin":
          return chat && act({ kind: "pin", pinned: !chat.pinned });
        case "mark-unread":
          return chat && act({ kind: "mark_read", read: chat.unread > 0 || chat.marked_unread });
        case "mute":
          return chat && act({ kind: "mute", until_ms: isMuted(chat.muted_until_ms) ? 0 : Date.now() + 8 * 3_600_000 });
        case "close-chat":
          return setOpen(null);
        case "zoom-in":
        case "zoom-out":
          return void savePrefs({ ...prefs, zoom: nextZoom(ZOOM_OPTIONS, prefs.zoom, a === "zoom-in" ? 1 : -1) }).catch(() => {});
        case "zoom-reset":
          return void savePrefs({ ...prefs, zoom: 100 }).catch(() => {});
        case "lock":
          return void commands.lockNow().catch(() => {});
        case "help":
          return setHelp((h) => !h);
        case "quick-switch":
          return setSwitcher((v) => !v);
        case "discreet":
          return void savePrefs({ ...prefs, discreet: !prefs.discreet }).catch(() => {});
        case "presentation":
          return void commands
            .presentationState()
            .then((on) => commands.setPresentation(!on))
            .catch(() => {});
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, prefs]);
  const offline = status.connection.kind !== "connected";

  async function openByJid(jid: string) {
    try {
      setOpen((await commands.openChat(jid)) as ChatSummary);
      setPane("chats");
    } catch {
      /* conversa indisponível: nada a abrir */
    }
  }

  return (
    // A barra de ícones e a barra de título formam um "L" na mesma cor; o conteúdo encaixa nele como um painel com
    // o canto de dentro arredondado (como no app oficial).
    <div className="grid h-full grid-cols-[72px_1fr] overflow-hidden bg-rail">
      <nav className="flex flex-col items-center gap-2 bg-rail pb-3 pt-1" aria-label={t("Navegação")}>
        <RailButton icon="chats" label={t("Conversas")} active={pane === "chats"} onClick={() => setPane("chats")} count={badges.unread} />
        <RailButton icon="status" label={t("Status")} active={pane === "status"} onClick={() => setPane("status")} dot={badges.status} />
        <RailButton icon="phone" label={t("Chamadas")} active={pane === "calls"} onClick={() => setPane("calls")} />
        <RailButton icon="community" label={t("Comunidades")} active={pane === "communities"} onClick={() => setPane("communities")} />
        <RailButton icon="contacts" label={t("Contatos")} active={pane === "contacts"} onClick={() => setPane("contacts")} />
        <div className="flex-1" />
        <RailButton icon="settings" label={t("Configurações")} active={pane === "settings" && settingsStart !== "profile"} onClick={() => {
          setSettingsStart(null);
          setSettingsKey((k) => k + 1);
          setPane("settings");
        }} />
        <RailProfile connected={status.connection.kind === "connected"} onOpen={() => {
          setSettingsStart("profile");
          setSettingsKey((k) => k + 1);
          setPane("settings");
        }} />
        <span className={`mb-1 mt-2 h-2.5 w-2.5 rounded-full ring-2 ring-rail ${toneClass[label.tone]}`} title={label.text} aria-label={label.text} role="status" />
      </nav>

      <div className="grid min-h-0 grid-cols-[minmax(300px,380px)_1fr] overflow-hidden rounded-tl-2xl border-l border-t border-border bg-surface">
      <aside className="flex min-h-0 flex-col border-r border-border bg-surface">
        {status.engine === "simulated" && (
          <p className="m-0 flex items-center gap-2 bg-warn/15 px-4 py-1.5 text-xs text-warn" role="status">
            <Icon name="info" size={14} />
            {t("Motor simulado: conversas fictícias, nada vai para o WhatsApp.")}
          </p>
        )}
        {offline && <ConnectionBanner state={status.connection} dot={toneClass[label.tone]} />}
        <NowPlaying onOpenChat={(j) => {
          setPane("chats");
          void openByJid(j);
        }} />
        <div className="min-h-0 flex-1">
          <Suspense fallback={null}>
          {pane === "chats" && <ChatList selected={open?.jid ?? null} onOpen={setOpen} />}
          {pane === "status" && <StatusList selected={statusTarget} onOpen={setStatusTarget} />}
          {pane === "calls" && <CallHistory onOpenChat={(j) => void openByJid(j)} />}
          {pane === "communities" && <CommunityList selected={community} onSelect={setCommunity} />}
          {pane === "contacts" && <Contacts onOpenChat={(j) => void openByJid(j)} />}
          {pane === "settings" && <Settings key={settingsKey} start={settingsStart} status={status} appearance={appearance[0]} onAppearance={appearance[1]} />}
          </Suspense>
        </div>
      </aside>

      <section className="min-h-0 min-w-0">
        <Suspense fallback={null}>
        {pane === "status" ? (
          <StatusMain target={statusTarget} onTarget={setStatusTarget} />
        ) : pane === "communities" && community ? (
          <CommunityPage key={community} jid={community} onOpenChat={(j) => void openByJid(j)} onGone={() => setCommunity(null)} />
        ) : open ? (
          <Conversation
            key={open.jid}
            chat={open}
            onOpenChat={(j) => void openByJid(j)}
            privateReply={privateReply?.to === open.jid ? privateReply.reply : null}
            onReplyPrivately={(to, reply) => {
              setPrivateReply({ to, reply });
              void openByJid(to);
            }}
          />
        ) : (
          <EmptyMain status={status} />
        )}
        </Suspense>
      </section>
      </div>
      {help && <ShortcutsDialog onClose={() => setHelp(false)} />}
      <UndoToasts />
      {switcher && <QuickSwitcher onPick={(j) => void openByJid(j)} onClose={() => setSwitcher(false)} />}
      {shared && (
        <ShareDialog
          paths={shared}
          onClose={() => setShared(null)}
          onPick={(jid) => {
            setShared(null);
            void openByJid(jid);
          }}
        />
      )}
    </div>
  );
}

function App({ onWorkspace }: { onWorkspace: (w: boolean) => void }) {
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const appearance = useAppearance();
  usePreferences(); // aplica o zoom desde a abertura
  // Os avisos do Windows saem no mesmo idioma da interface.
  useEffect(() => void commands.setUiLanguage(currentLang()).catch(() => {}), []);
  const [chosen, setChosen] = useState<boolean | null>(null);

  useEffect(() => {
    void commands
      .appearanceChosen()
      .then(setChosen)
      .catch(() => setChosen(true));
  }, []);

  useEffect(() => {
    const refresh = () =>
      commands
        .appStatus()
        .then((s) => setStatus(s as AppStatus))
        .catch((e: unknown) => setError(errorText(e)));
    void refresh();
    const a = events.connectionChangedEvent.listen((e) =>
      setStatus((s) => (s ? { ...s, connection: e.payload as ConnectionState } : s)),
    );
    const b = events.sessionWipedEvent.listen(() => void refresh());
    requestAnimationFrame(() => void commands.uiReady());
    void runSnapshots();
    return () => {
      void a.then((f) => f());
      void b.then((f) => f());
    };
  }, []);

  const inWorkspace =
    !!status && chosen === true && ["connected", "connecting", "disconnected"].includes(status.connection.kind);
  useEffect(() => onWorkspace(inWorkspace), [inWorkspace, onWorkspace]);

  if (error)
    return (
      <Centered>
        <Notice icon="alert" title={t("Falha ao iniciar")}>
          {t("Não foi possível ler o estado do núcleo:")} {error}
        </Notice>
      </Centered>
    );
  if (chosen === false)
    return (
      <Centered simulated={status?.engine === "simulated"}>
        <Welcome appearance={appearance} onDone={() => setChosen(true)} />
      </Centered>
    );
  if (!status || chosen === null)
    return (
      <Centered>
        <p className="m-0 text-sm text-muted">{t("Iniciando…")}</p>
      </Centered>
    );
  const working = ["connected", "connecting", "disconnected"].includes(status.connection.kind);
  return working ? (
    <Workspace status={status} appearance={appearance} />
  ) : (
    <Centered simulated={status.engine === "simulated"}>
      <StateScreen status={status} />
    </Centered>
  );
}

/** Janela inteira: barra de título própria em cima e o app embaixo. */
function Root() {
  const [workspace, setWorkspace] = useState(false);
  const lock = useLock();
  // Bloqueio do app (K09): enquanto travado, nada do app é montado.
  const locked = lock?.locked ?? false;
  return (
    <div className="flex h-full flex-col">
      <TitleBar workspace={workspace && !locked} />
      {!locked && <UpdateBanner />}
      {!locked && <CrashBanner />}
      {!locked && <WhatsNew />}
      <div className="min-h-0 flex-1">
        {lock == null ? null : locked ? (
          <LockScreen state={lock} />
        ) : (
          <>
            <App onWorkspace={setWorkspace} />
            {workspace && <CallOverlay />}
          </>
        )}
      </div>
    </div>
  );
}

// Janela separada de uma conversa (popout.rs): só a conversa; a janela principal monta o app inteiro.
const popout = popoutChat();
// Vídeo em janela flutuante (0.1.14): só o player.
const floating = popoutVideo();
// A fonte de emoji própria só entra no texto se desenhar neste computador (emojiFont.ts).
void checkEmojiFont();
createRoot(document.getElementById("root")!).render(
  <StrictMode>{floating ? <VideoWindow {...floating} /> : popout ? <ChatWindow jid={popout} /> : <Root />}</StrictMode>,
);
