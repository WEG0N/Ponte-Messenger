// Configurações (0.1.13): a tela inicial mostra o perfil, a busca e a lista de seções com ícone, título e resumo; cada
// seção abre no lugar da lista, com o botão de voltar.
import { useEffect, useMemo, useState } from "react";
import { commands, events, type AppStatus, type Appearance, type ProfileView, type TranscriptionState, type TranslationState } from "../../lib/ipc/bindings";
import { formatSize } from "../../lib/format";
import { connectionLabel } from "../../lib/status";
import { Icon, type IconName } from "../../ui/Icon";
import { PrivacySettings } from "./PrivacySettings";
import { LockSettings } from "./LockSettings";
import { AboutSettings } from "./AboutSettings";
import { ReleaseNotes } from "./ReleaseNotes";
import { StorageSettings } from "./StorageSettings";
import { ProfileSettings } from "./ProfileSettings";
import { AppearancePicker } from "./AppearancePicker";
import { DeviceSettings } from "./DeviceSettings";
import { QuickReplySettings } from "./QuickReplySettings";
import { AccountSettings } from "./Accounts";
import { ChatSettings, LanguageSetting, NotificationSettings, StartupSettings, TextSizeSetting, ZoomSetting } from "./PreferenceSettings";
import { ShortcutsDialog } from "../shortcuts/ShortcutsDialog";
import { Avatar } from "../chats/Avatar";
import { errorText, t } from "../../lib/i18n";

const toneClass = { ok: "bg-ok", warn: "bg-warn", danger: "bg-danger", muted: "bg-muted" } as const;

function Section({ title, children }: { title?: string; children: React.ReactNode }) {
  return (
    <section className="flex flex-col gap-3">
      {title && <h2 className="m-0 text-xs font-semibold uppercase tracking-wide text-muted">{title}</h2>}
      {children}
    </section>
  );
}

/** Transcrição de mensagens de voz (D08): desligada até o usuário ativar, que baixa o modelo. */
function TranscriptionSettings() {
  const [st, setSt] = useState<TranscriptionState | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void commands.transcriptionState().then(setSt).catch(() => {});
    const un = events.transcriptionStateEvent.listen((e) => setSt(e.payload));
    return () => {
      void un.then((f) => f());
    };
  }, []);
  if (!st) return null;
  const run = (p: Promise<unknown>) => void p.catch((e: unknown) => setError(errorText(e))).then(() => commands.transcriptionState().then(setSt));
  return (
    <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
      <div className="flex items-center justify-between gap-3">
        <div>
          <div className="font-medium">{t("Transcrever mensagens de voz")}</div>
          <div className="text-xs text-muted">{t("Roda neste computador: o áudio não é enviado para lugar nenhum.")}</div>
        </div>
        {st.installed ? (
          <button type="button" className="shrink-0 rounded-lg px-3 py-1.5 text-danger hover:bg-surface" onClick={() => run(commands.disableTranscription())}>
            {t("Desativar")}
          </button>
        ) : (
          <button
            type="button"
            disabled={!st.supported || st.downloading}
            className="shrink-0 rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50"
            onClick={() => run(commands.enableTranscription())}
          >
            {st.downloading ? `${Math.round((st.progress ?? 0) * 100)}%` : t("Ativar")}
          </button>
        )}
      </div>
      {!st.installed && st.supported && !st.downloading && (
        <p className="m-0 text-xs text-muted">{t("Ativar baixa o modelo de reconhecimento de fala (")}{formatSize(st.size)}{t(") uma vez.")}</p>
      )}
      {st.downloading && (
        <div className="flex items-center gap-2">
          <span className="h-1.5 flex-1 overflow-hidden rounded-full bg-surface">
            <span className="block h-full bg-accent" style={{ width: `${(st.progress ?? 0) * 100}%` }} />
          </span>
          <button type="button" className="text-xs text-muted hover:text-text" onClick={() => run(commands.disableTranscription())}>
            {t("Cancelar")}
          </button>
        </div>
      )}
      {!st.supported && <p className="m-0 text-xs text-muted">{t("Este processador não tem as instruções (AVX2) necessárias para transcrever.")}</p>}
      {(error ?? st.error) && <p className="m-0 text-xs text-danger">{error ?? st.error}</p>}
      {st.installed && <p className="m-0 text-xs text-muted">{t("Pronto: use \"Transcrever\" nas mensagens de voz.")}</p>}
    </div>
  );
}

/** Tradução de mensagens (0.1.14): desligada até o usuário ativar, que baixa o modelo (~1,7 GB). */
function TranslationSettings() {
  const [st, setSt] = useState<TranslationState | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void commands.translationState().then(setSt).catch(() => {});
    const un = events.translationStateEvent.listen((e) => setSt(e.payload));
    return () => {
      void un.then((f) => f());
    };
  }, []);
  if (!st) return null;
  const run = (p: Promise<unknown>) => void p.catch((e: unknown) => setError(errorText(e))).then(() => commands.translationState().then(setSt));
  return (
    <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
      <div className="flex items-center justify-between gap-3">
        <div>
          <div className="font-medium">{t("Traduzir mensagens")}</div>
          <div className="text-xs text-muted">{t("Roda neste computador: o texto não é enviado para lugar nenhum. Traduz para a língua do Ponte.")}</div>
        </div>
        {st.installed ? (
          <button type="button" className="shrink-0 rounded-lg px-3 py-1.5 text-danger hover:bg-surface" onClick={() => run(commands.disableTranslation())}>
            {t("Desativar")}
          </button>
        ) : (
          <button
            type="button"
            disabled={st.downloading}
            className="shrink-0 rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent disabled:opacity-50"
            onClick={() => run(commands.enableTranslation())}
          >
            {st.downloading ? `${Math.round((st.progress ?? 0) * 100)}%` : t("Ativar")}
          </button>
        )}
      </div>
      {!st.installed && !st.downloading && (
        <p className="m-0 text-xs text-muted">
          {t("Ativar baixa o modelo de tradução (")}
          {formatSize(st.size)}
          {t(") uma vez. Enquanto traduz, ele usa cerca de 2 GB de memória.")}
        </p>
      )}
      {st.downloading && (
        <div className="flex items-center gap-2">
          <span className="h-1.5 flex-1 overflow-hidden rounded-full bg-surface">
            <span className="block h-full bg-accent" style={{ width: `${(st.progress ?? 0) * 100}%` }} />
          </span>
          <button type="button" className="text-xs text-muted hover:text-text" onClick={() => run(commands.disableTranslation())}>
            {t("Cancelar")}
          </button>
        </div>
      )}
      {(error ?? st.error) && <p className="m-0 text-xs text-danger">{error ?? st.error}</p>}
      {st.installed && <p className="m-0 text-xs text-muted">{t("Pronto: use \"Traduzir\" no menu de uma mensagem.")}</p>}
    </div>
  );
}

function LogoutButton() {
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function doLogout() {
    setBusy(true);
    setError(null);
    try {
      await commands.logout();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }
  if (!confirming) {
    return (
      <button type="button" className={`${rowClass} text-danger`} onClick={() => setConfirming(true)}>
        <Icon name="logout" size={22} className="shrink-0" />
        <span className="text-[15px]">{t("Desconectar este computador")}</span>
      </button>
    );
  }
  return (
    <div className="mx-2 flex flex-col gap-3 rounded-xl border border-danger/40 bg-surface-2 p-3 text-sm">
      <p className="m-0">
        {t("Este computador sai dos dispositivos conectados da sua conta, e a chave e o banco locais são apagados. Para usar de novo, será preciso vincular outra vez.")}
      </p>
      <div className="flex gap-2">
        <button
          type="button"
          className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white disabled:opacity-60"
          onClick={() => void doLogout()}
          disabled={busy}
        >
          {busy ? t("Desconectando…") : t("Desconectar")}
        </button>
        <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface" onClick={() => setConfirming(false)} disabled={busy}>
          {t("Cancelar")}
        </button>
      </div>
      {error && <p className="m-0 text-danger">{error}</p>}
    </div>
  );
}

const rowClass = "flex w-full items-center gap-5 rounded-xl px-4 py-3 text-left hover:bg-surface-2 focus-visible:bg-surface-2 focus-visible:outline-none";

type PageId = "general" | "profile" | "account" | "privacy" | "chats" | "calls" | "notifications" | "storage" | "keys" | "help";

type Page = { id: PageId; icon: IconName; title: string; hint: string; words: string };

/** As seções, na ordem da tela inicial. `words` são termos a mais para a busca achar a seção. */
function pages(): Page[] {
  return [
    { id: "general", icon: "monitor", title: t("Geral"), hint: t("Iniciar com o Windows, idioma, tamanho da interface"), words: t("bandeja atalho global atualizações zoom") },
    { id: "profile", icon: "user", title: t("Perfil"), hint: t("Nome, foto do perfil, recado"), words: t("aparelhos conectados") },
    { id: "account", icon: "key", title: t("Conta"), hint: t("Conexão, banco local, outras contas"), words: t("versão cifrado desconectar trocar de conta") },
    { id: "privacy", icon: "lock", title: t("Privacidade"), hint: t("Contatos bloqueados, mensagens temporárias, bloqueio do app"), words: t("visto por último confirmação de leitura senha prévias de link") },
    { id: "chats", icon: "chats", title: t("Conversas"), hint: t("Tema, papel de parede, tamanho do texto, respostas rápidas"), words: t("cores escuro claro modo discreto enter corretor emoji baixar sozinho transcrição mensagens de voz tradução traduzir") },
    { id: "calls", icon: "video", title: t("Vídeo e voz"), hint: t("Câmera, microfone e alto-falantes"), words: t("chamadas testar som eco") },
    { id: "notifications", icon: "bell", title: t("Notificações"), hint: t("Mensagens, grupos, chamadas, sons, não perturbe"), words: t("avisos silenciar") },
    { id: "storage", icon: "storage", title: t("Armazenamento"), hint: t("Mídia neste computador, liberar espaço"), words: t("arquivos disco") },
    { id: "keys", icon: "keyboard", title: t("Atalhos do teclado"), hint: t("A lista completa também abre com Ctrl+/"), words: t("teclas") },
    { id: "help", icon: "info", title: t("Ajuda e sobre"), hint: t("Novidades, relatar problema, licenças"), words: t("notas da atualização versão código-fonte") },
  ];
}

/** Sem acentos e em minúsculas, para a busca achar "notificacoes" e "Notificações". */
export const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

export function matchPages(list: Page[], query: string): Page[] {
  const q = fold(query.trim());
  if (!q) return list;
  return list.filter((p) => fold(`${p.title} ${p.hint} ${p.words}`).includes(q));
}

/** O topo da tela inicial: a foto grande com o recado num balão, como no celular. Clicar abre o perfil. */
function ProfileHero({ profile, onOpen }: { profile: ProfileView; onOpen: () => void }) {
  return (
    <button type="button" className="group mx-auto flex flex-col items-center pb-2 pt-3" onClick={onOpen} aria-label={t("Abrir o perfil")}>
      {profile.about && (
        <span className="relative z-10 mb-[-10px] max-w-[260px] truncate rounded-full bg-surface px-4 py-1.5 text-sm text-muted shadow-md ring-1 ring-border">
          {profile.about}
        </span>
      )}
      <span className="rounded-full ring-accent/0 transition group-hover:ring-4 group-hover:ring-accent/25">
        <Avatar id={profile.jid} name={profile.name} size={120} />
      </span>
    </button>
  );
}

export function Settings({
  status,
  appearance,
  onAppearance,
  start = null,
}: {
  start?: PageId | null;
  status: AppStatus;
  appearance: Appearance;
  onAppearance: (a: Appearance) => Promise<void>;
}) {
  const [error, setError] = useState<string | null>(null);
  const [page, setPage] = useState<PageId | null>(start);
  const [query, setQuery] = useState("");
  const [keys, setKeys] = useState(false);
  const [profile, setProfile] = useState<ProfileView | null>(null);
  const label = connectionLabel(status.connection);
  const set = (a: Appearance) => onAppearance(a).catch((e: unknown) => setError(errorText(e)));
  const all = useMemo(pages, []);
  const shown = matchPages(all, query);

  // O perfil vem do servidor; sem conexão a tela inicial fica só com o título, a busca e a lista.
  useEffect(() => {
    if (page !== null) return;
    void commands
      .ownProfile()
      .then(setProfile)
      .catch(() => {});
  }, [page]);

  const open = (id: PageId) => {
    if (id === "keys") setKeys(true);
    else setPage(id);
  };

  if (page) {
    const current = all.find((p) => p.id === page);
    return (
      <div className="flex h-full flex-col">
        <header className="flex items-center gap-2 px-3 pb-3 pt-4">
          <button type="button" className="rounded-full p-2 hover:bg-surface-2" aria-label={t("Voltar")} onClick={() => setPage(null)}>
            <Icon name="back" size={20} />
          </button>
          <h1 className="m-0 text-xl font-semibold">{current?.title}</h1>
        </header>
        <div className="flex min-h-0 flex-1 flex-col gap-7 overflow-y-auto px-5 pb-6">
          {page === "general" && (
            <>
              <Section>
                <StartupSettings />
              </Section>
              <Section title={t("Idioma e tamanho")}>
                <LanguageSetting />
                <ZoomSetting />
              </Section>
            </>
          )}
          {page === "profile" && (
            <Section>
              <ProfileSettings />
            </Section>
          )}
          {page === "account" && (
            <Section>
              <dl className="m-0 flex flex-col divide-y divide-border rounded-xl bg-surface-2 text-sm">
                <div className="flex items-center justify-between gap-4 px-3 py-2.5">
                  <dt className="text-muted">{t("Conexão")}</dt>
                  <dd className="m-0 inline-flex items-center gap-2">
                    <span className={`h-2 w-2 rounded-full ${toneClass[label.tone]}`} aria-hidden />
                    {label.text}
                  </dd>
                </div>
                <div className="flex items-center justify-between gap-4 px-3 py-2.5">
                  <dt className="text-muted">{t("Banco local")}</dt>
                  <dd className="m-0 inline-flex items-center gap-1.5">
                    <Icon name="lock" size={15} />
                    {t("Cifrado (SQLCipher")} {status.db_cipher_version})
                  </dd>
                </div>
                <div className="flex items-center justify-between gap-4 px-3 py-2.5">
                  <dt className="text-muted">{t("Nome no celular")}</dt>
                  <dd className="m-0">{status.device_name}</dd>
                </div>
                <div className="flex items-center justify-between gap-4 px-3 py-2.5">
                  <dt className="text-muted">{t("Versão")}</dt>
                  <dd className="m-0">{status.version}</dd>
                </div>
              </dl>
              <AccountSettings />
            </Section>
          )}
          {page === "privacy" && (
            <>
              <Section>
                <PrivacySettings />
              </Section>
              <Section title={t("Bloqueio do app")}>
                <LockSettings />
              </Section>
            </>
          )}
          {page === "chats" && (
            <>
              <Section title={t("Tema")}>
                <AppearancePicker value={appearance} onChange={(a) => void set(a)} />
                <TextSizeSetting />
                {error && <p className="m-0 text-sm text-danger">{error}</p>}
              </Section>
              <Section title={t("Conversas")}>
                <ChatSettings />
              </Section>
              <QuickReplySettings />
              <Section title={t("Mensagens de voz")}>
                <TranscriptionSettings />
              </Section>
              <Section title={t("Tradução")}>
                <TranslationSettings />
              </Section>
            </>
          )}
          {page === "calls" && (
            <Section>
              <DeviceSettings />
            </Section>
          )}
          {page === "notifications" && (
            <Section>
              <NotificationSettings />
            </Section>
          )}
          {page === "storage" && (
            <Section>
              <StorageSettings />
            </Section>
          )}
          {page === "help" && (
            <>
              <Section title={t("Notas da atualização")}>
                <ReleaseNotes version={status.version} />
              </Section>
              <Section title={t("Sobre")}>
                <AboutSettings version={status.version} />
              </Section>
            </>
          )}
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col">
      {keys && <ShortcutsDialog onClose={() => setKeys(false)} />}
      <header className="px-5 pb-3 pt-5">
        <h1 className="m-0 truncate text-xl font-semibold">{profile?.name || t("Configurações")}</h1>
      </header>
      <div className="px-5 pb-2">
        <label className="flex items-center gap-2 rounded-full bg-surface-2 px-4 py-2 text-sm text-muted focus-within:ring-2 focus-within:ring-accent">
          <Icon name="search" size={18} />
          <input
            type="search"
            className="min-w-0 flex-1 bg-transparent text-text outline-none placeholder:text-muted"
            placeholder={t("Pesquisar nas configurações")}
            aria-label={t("Pesquisar nas configurações")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-4">
        {profile && !query && <ProfileHero profile={profile} onOpen={() => setPage("profile")} />}
        <nav aria-label={t("Configurações")} className="flex flex-col pt-2">
          {shown.map((p) => (
            <button key={p.id} type="button" data-settings-row={p.id} className={rowClass} onClick={() => open(p.id)}>
              <Icon name={p.icon} size={22} className="shrink-0 text-muted" />
              <span className="min-w-0">
                <span className="block text-[15px]">{p.title}</span>
                <span className="block text-[13px] leading-snug text-muted">{p.hint}</span>
              </span>
            </button>
          ))}
          {shown.length === 0 && <p className="m-0 px-4 py-6 text-center text-sm text-muted">{t("Nada encontrado.")}</p>}
        </nav>
        {!query && (
          <div className="mt-2 border-t border-border pt-2">
            <LogoutButton />
          </div>
        )}
      </div>
    </div>
  );
}
