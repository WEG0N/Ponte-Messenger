// Interface do Ponte (Fase 3): vinculação, estado da conexão e desvinculação.
// Regra do projeto: nenhum botão sem função — cada um chama uma ação real do núcleo.
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import "./styles/app.css";
import { commands, events, type AppStatus, type ConnectionState } from "./lib/ipc/bindings";
import { connectionLabel, engineLabel, formatDuration, type Tone } from "./lib/status";
import { Pairing } from "./features/pairing/Pairing";
import { ChatList } from "./features/chats/ChatList";
import { Conversation } from "./features/chats/Conversation";
import { Contacts } from "./features/chats/Contacts";
import type { ChatSummary, ChatList as ChatListData } from "./lib/ipc/bindings";

const toneClass: Record<Tone, string> = {
  ok: "bg-ok",
  warn: "bg-warn",
  danger: "bg-danger",
  muted: "bg-muted",
};

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-6 border-b border-border py-3 last:border-0">
      <dt className="text-sm text-muted">{label}</dt>
      <dd className="m-0 text-right text-sm">{children}</dd>
    </div>
  );
}

function Notice({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="rounded-card border border-border bg-surface p-6" role="alert">
      <h2 className="m-0 mb-2 text-lg font-semibold">{title}</h2>
      <div className="text-sm">{children}</div>
    </section>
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
      setError(String(e));
      setBusy(false);
    }
  }
  if (!confirming) {
    return (
      <button type="button" className="text-sm text-danger underline" onClick={() => setConfirming(true)}>
        Desconectar este computador
      </button>
    );
  }
  return (
    <div className="flex flex-col gap-2 rounded-card border border-danger p-3 text-sm">
      <p className="m-0">
        Este computador será removido dos dispositivos conectados da sua conta, e a chave e o banco locais serão
        apagados. Para usar de novo, será preciso vincular outra vez.
      </p>
      <div className="flex gap-3">
        <button
          type="button"
          className="rounded-card bg-danger px-3 py-1.5 font-medium text-white disabled:opacity-60"
          onClick={() => void doLogout()}
          disabled={busy}
        >
          {busy ? "Desconectando…" : "Desconectar"}
        </button>
        <button type="button" className="underline" onClick={() => setConfirming(false)} disabled={busy}>
          Cancelar
        </button>
      </div>
      {error && <p className="m-0 text-danger">{error}</p>}
    </div>
  );
}

function Body({ status }: { status: AppStatus }) {
  const c = status.connection;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function restart() {
    setBusy(true);
    setError(null);
    try {
      await commands.restartEngine();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  switch (c.kind) {
    case "not_linked":
    case "pairing":
      return <Pairing deviceName={status.device_name} />;
    case "logged_out":
      return (
        <Notice title="Conta desvinculada">
          A chave e o banco locais foram apagados. Preparando uma nova vinculação…
        </Notice>
      );
    case "replaced":
      return (
        <Notice title="Sessão aberta em outro lugar">
          <p className="mt-0">
            Esta conta foi aberta em outra janela ou outro computador com as mesmas credenciais, e o Ponte parou de
            reconectar para não disputar a sessão.
          </p>
          <button
            type="button"
            className="rounded-card bg-accent px-4 py-2 font-medium text-white disabled:opacity-60"
            onClick={() => void restart()}
            disabled={busy}
          >
            {busy ? "Reconectando…" : "Usar aqui"}
          </button>
          {error && <p className="text-danger">{error}</p>}
        </Notice>
      );
    case "client_outdated":
      return (
        <Notice title="Versão do Ponte recusada">
          O WhatsApp não aceita mais esta versão do cliente. É preciso atualizar o Ponte; enquanto isso, nenhuma
          tentativa de conexão é feita.
        </Notice>
      );
    case "temporarily_banned":
      return (
        <Notice title="Conta restrita temporariamente">
          O WhatsApp restringiu esta conta
          {c.retry_in_secs != null ? ` por ${formatDuration(c.retry_in_secs)}` : ""}. O Ponte não vai insistir na
          conexão durante esse período.
        </Notice>
      );
    default:
      return <Workspace status={status} />;
  }
}

function Account({ status }: { status: AppStatus }) {
  const label = connectionLabel(status.connection);
  return (
        <section className="rounded-card border border-border bg-surface px-5 py-2" aria-live="polite">
          <dl className="m-0">
            <Row label="Conexão">
              <span className="inline-flex items-center gap-2">
                <span className={`inline-block h-2 w-2 rounded-full ${toneClass[label.tone]}`} aria-hidden />
                {label.text}
              </span>
            </Row>
            <Row label="Banco local">{`Cifrado — SQLCipher ${status.db_cipher_version}`}</Row>
            <Row label="Versão">{status.version}</Row>
          </dl>
          <div className="py-3">
            <LogoutButton />
          </div>
        </section>
  );
}

type Pane = "chats" | "contacts" | "account";

function Workspace({ status }: { status: AppStatus }) {
  const [pane, setPane] = useState<Pane>("chats");
  const [open, setOpen] = useState<ChatSummary | null>(null);
  const label = connectionLabel(status.connection);

  async function openByJid(jid: string) {
    const all = (await commands.listChats("all", null)) as ChatListData;
    const arch = (await commands.listChats("archived", null)) as ChatListData;
    const found = [...all.chats, ...arch.chats].find((c) => c.jid === jid);
    if (found) {
      setOpen(found);
      setPane("chats");
    }
  }

  const tab = (id: Pane, text: string) => (
    <button
      type="button"
      role="tab"
      aria-selected={pane === id}
      className={`px-3 py-2 text-sm ${pane === id ? "border-b-2 border-accent font-medium" : "text-muted"}`}
      onClick={() => setPane(id)}
    >
      {text}
    </button>
  );

  return (
    <div className="grid min-h-0 flex-1 grid-cols-[minmax(300px,380px)_1fr] overflow-hidden rounded-card border border-border bg-surface">
      <aside className="flex min-h-0 flex-col border-r border-border">
        <div className="flex items-center justify-between border-b border-border pr-3">
          <nav className="flex" role="tablist">
            {tab("chats", "Conversas")}
            {tab("contacts", "Contatos")}
            {tab("account", "Conta")}
          </nav>
          <span className={`inline-block h-2 w-2 rounded-full ${toneClass[label.tone]}`} title={label.text} aria-label={label.text} />
        </div>
        <div className="min-h-0 flex-1">
          {pane === "chats" && <ChatList selected={open?.jid ?? null} onOpen={setOpen} />}
          {pane === "contacts" && <Contacts onOpenChat={(j) => void openByJid(j)} />}
          {pane === "account" && (
            <div className="p-3">
              <Account status={status} />
            </div>
          )}
        </div>
      </aside>
      <section className="min-h-0 bg-bg">
        {open ? (
          <Conversation key={open.jid} chat={open} />
        ) : (
          <div className="flex h-full flex-col items-center justify-center gap-2 p-6 text-center text-sm text-muted">
            <p className="m-0 text-lg font-medium text-text">Ponte</p>
            <p className="m-0">{label.text}. Escolha uma conversa para ver o histórico.</p>
          </div>
        )}
      </section>
    </div>
  );
}

function App() {
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const refresh = () =>
      commands
        .appStatus()
        .then((s) => setStatus(s as AppStatus))
        .catch((e: unknown) => setError(String(e)));
    void refresh();
    const a = events.connectionChangedEvent.listen((e) =>
      setStatus((s) => (s ? { ...s, connection: e.payload as ConnectionState } : s)),
    );
    const b = events.sessionWipedEvent.listen(() => void refresh());
    requestAnimationFrame(() => void commands.uiReady());
    return () => {
      void a.then((f) => f());
      void b.then((f) => f());
    };
  }, []);

  return (
    <main
      className={`mx-auto flex h-full flex-col gap-3 px-4 py-4 ${
        status && ["connected", "connecting", "disconnected"].includes(status.connection.kind) ? "max-w-none" : "max-w-3xl justify-center"
      }`}
    >
      <header>
        <h1 className="m-0 text-2xl font-semibold">Ponte</h1>
        <p className="m-0 text-sm text-muted">Cliente independente. Não é um produto oficial do WhatsApp ou da Meta.</p>
      </header>
      {status?.engine === "simulated" && (
        <p className="m-0 rounded-card border border-warn px-3 py-2 text-sm" role="status">
          Motor {engineLabel("simulated")}.
        </p>
      )}
      {error && <p className="text-sm text-danger">Falha ao ler o estado do núcleo: {error}</p>}
      {!status && !error && <p className="text-sm text-muted">Iniciando…</p>}
      {status && <Body status={status} />}
    </main>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
