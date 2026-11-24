// Fase 2 (Fundação): a interface só mostra o estado real do núcleo. Nenhum botão sem função (regra 2 do projeto).
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import "./styles/app.css";
import { commands, events, type AppStatus, type ConnectionState } from "./lib/ipc/bindings";
import { connectionLabel, engineLabel, type Tone } from "./lib/status";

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

function App() {
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    // Erros do comando (Result::Err no Rust) chegam como exceção.
    commands
      .appStatus()
      .then((s) => setStatus(s))
      .catch((e: unknown) => setError(String(e)));
    const un = events.connectionChangedEvent.listen((e) =>
      setStatus((s) => (s ? { ...s, connection: e.payload as ConnectionState } : s)),
    );
    requestAnimationFrame(() => void commands.uiReady());
    return () => {
      void un.then((f) => f());
    };
  }, []);

  const conn = status ? connectionLabel(status.connection) : null;

  return (
    <main className="mx-auto flex h-full max-w-xl flex-col justify-center px-4">
      <h1 className="mb-1 text-2xl font-semibold">Ponte</h1>
      <p className="mb-6 text-sm text-muted">Versão de fundação (Fase 2). Não é um produto oficial do WhatsApp ou da Meta.</p>
      <section className="rounded-card border border-border bg-surface px-5 py-2" aria-live="polite">
        {error && <p className="py-3 text-sm text-danger">Falha ao ler o estado do núcleo: {error}</p>}
        {!status && !error && <p className="py-3 text-sm text-muted">Lendo o estado do núcleo…</p>}
        {status && conn && (
          <dl className="m-0">
            <Row label="Conexão">
              <span className="inline-flex items-center gap-2">
                <span className={`inline-block h-2 w-2 rounded-full ${toneClass[conn.tone]}`} aria-hidden />
                {conn.text}
              </span>
            </Row>
            <Row label="Motor">{engineLabel(status.engine)}</Row>
            <Row label="Banco local">{`Cifrado — SQLCipher ${status.db_cipher_version}`}</Row>
            <Row label="Versão">{status.version}</Row>
          </dl>
        )}
      </section>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
