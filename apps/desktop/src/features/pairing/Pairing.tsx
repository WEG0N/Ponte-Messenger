// Vinculação (A01, A02): QR que se renova sozinho e alternativa por número de telefone.
// Todo botão aqui executa uma ação real do núcleo.
import { useEffect, useState } from "react";
import { commands, events, type PairingQr } from "../../lib/ipc/bindings";
import { formatDuration, isPlausiblePhone } from "../../lib/status";

function useCountdown(seconds: number | null, key: unknown): number | null {
  const [left, setLeft] = useState(seconds);
  useEffect(() => {
    setLeft(seconds);
    if (seconds == null) return;
    const id = setInterval(() => setLeft((s) => (s == null || s <= 0 ? 0 : s - 1)), 1000);
    return () => clearInterval(id);
  }, [seconds, key]);
  return left;
}

function QrPanel({ deviceName }: { deviceName: string }) {
  const [qr, setQr] = useState<PairingQr | null>(null);
  const [exhausted, setExhausted] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const left = useCountdown(qr?.valid_for_secs ?? null, qr?.svg);

  useEffect(() => {
    void commands.currentPairingQr().then((q) => q && setQr(q));
    const a = events.pairingQrEvent.listen((e) => {
      setExhausted(false);
      setQr(e.payload as PairingQr);
    });
    const b = events.pairingQrExhaustedEvent.listen(() => {
      setQr(null);
      setExhausted(true);
    });
    return () => {
      void a.then((f) => f());
      void b.then((f) => f());
    };
  }, []);

  async function regenerate() {
    setBusy(true);
    setError(null);
    try {
      await commands.restartEngine();
      setExhausted(false);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex flex-col items-center gap-3">
      <div className="flex h-[280px] w-[280px] items-center justify-center rounded-card border border-border bg-white p-2">
        {qr && !exhausted && (
          // SVG gerado no núcleo (crate qrcode), sem conteúdo externo.
          <div aria-label="QR de vinculação" role="img" dangerouslySetInnerHTML={{ __html: qr.svg }} />
        )}
        {!qr && !exhausted && <p className="text-sm text-muted">Gerando o QR…</p>}
        {exhausted && (
          <div className="flex flex-col items-center gap-3 px-4 text-center">
            <p className="text-sm text-muted">O QR expirou sem ser lido.</p>
            <button
              type="button"
              className="rounded-card bg-accent px-4 py-2 text-sm font-medium text-white disabled:opacity-60"
              onClick={() => void regenerate()}
              disabled={busy}
            >
              {busy ? "Gerando…" : "Gerar novo QR"}
            </button>
          </div>
        )}
      </div>
      {qr && !exhausted && left != null && (
        <p className="text-xs text-muted" aria-live="polite">
          Este QR se renova sozinho em {formatDuration(left)}.
        </p>
      )}
      {error && <p className="text-sm text-danger">{error}</p>}
      <p className="text-xs text-muted">No celular, este computador aparecerá como “{deviceName}”.</p>
    </div>
  );
}

function PhonePanel() {
  const [phone, setPhone] = useState("");
  const [code, setCode] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const un = events.pairingCodeFailedEvent.listen((e) => {
      const r = (e.payload as { retry_in_secs: number | null }).retry_in_secs;
      setCode(null);
      setError(
        r != null
          ? `O WhatsApp recusou o pedido. Tente de novo em ${formatDuration(r)}.`
          : "O WhatsApp recusou o pedido de código.",
      );
    });
    return () => {
      void un.then((f) => f());
    };
  }, []);

  async function submit(ev: React.FormEvent) {
    ev.preventDefault();
    setBusy(true);
    setError(null);
    try {
      setCode(await commands.requestPairCode(phone));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  if (code) {
    return (
      <div className="flex flex-col gap-3">
        <p className="text-sm">No celular, toque em <b>Conectar com número de telefone</b> e digite:</p>
        <p className="font-mono text-3xl font-semibold tracking-widest" aria-label="código de vinculação">
          {code}
        </p>
        <p className="text-xs text-muted">O código vale por cerca de 3 minutos.</p>
      </div>
    );
  }

  return (
    <form className="flex flex-col gap-3" onSubmit={(e) => void submit(e)}>
      <label className="text-sm" htmlFor="phone">
        Número do WhatsApp, com DDI e DDD
      </label>
      <input
        id="phone"
        type="tel"
        inputMode="tel"
        autoComplete="off"
        placeholder="+55 11 99999-0000"
        className="rounded-card border border-border bg-surface px-3 py-2 text-sm"
        value={phone}
        onChange={(e) => setPhone(e.target.value)}
      />
      <button
        type="submit"
        className="self-start rounded-card bg-accent px-4 py-2 text-sm font-medium text-white disabled:opacity-60"
        disabled={busy || !isPlausiblePhone(phone)}
      >
        {busy ? "Pedindo código…" : "Pedir código"}
      </button>
      {error && <p className="text-sm text-danger">{error}</p>}
    </form>
  );
}

export function Pairing({ deviceName }: { deviceName: string }) {
  const [mode, setMode] = useState<"qr" | "phone">("qr");
  return (
    <section className="grid gap-8 rounded-card border border-border bg-surface p-6 md:grid-cols-[1fr_auto]">
      <div className="flex flex-col gap-4">
        <h2 className="m-0 text-lg font-semibold">Vincular sua conta</h2>
        <ol className="m-0 flex list-decimal flex-col gap-2 pl-5 text-sm">
          <li>Abra o WhatsApp no celular.</li>
          <li>
            Toque em <b>Mais opções ⋮</b> (Android) ou <b>Configurações</b> (iPhone).
          </li>
          <li>
            Toque em <b>Dispositivos conectados</b> e depois em <b>Conectar dispositivo</b>.
          </li>
          <li>{mode === "qr" ? "Aponte a câmera para o QR ao lado." : "Siga as instruções abaixo."}</li>
        </ol>
        {mode === "phone" && <PhonePanel />}
        <button
          type="button"
          className="self-start text-sm text-accent underline"
          onClick={() => setMode((m) => (m === "qr" ? "phone" : "qr"))}
        >
          {mode === "qr" ? "Vincular com número de telefone" : "Voltar para o QR"}
        </button>
      </div>
      {mode === "qr" && <QrPanel deviceName={deviceName} />}
    </section>
  );
}
