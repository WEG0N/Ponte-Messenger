// Enviar localização (0.1.14): a posição atual pelo Windows, ou coordenadas/link de mapa colados. Nome e endereço são
// opcionais. Não carrega mapa nenhum aqui dentro (isso entregaria a posição a um servidor de mapas): "Ver no mapa"
// abre o navegador só se a pessoa pedir.
import { useEffect, useState } from "react";
import { commands } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { formatCoords, mapLink, parseCoords, type Coords } from "../../lib/location";
import { Icon } from "../../ui/Icon";

export function LocationDialog({ chat, onClose, onSent }: { chat: string; onClose: () => void; onSent: () => void }) {
  const [typed, setTyped] = useState("");
  const [found, setFound] = useState<(Coords & { accuracy: number }) | null>(null);
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [locating, setLocating] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const coords: Coords | null = typed.trim() ? parseCoords(typed) : found;

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [busy, onClose]);

  function locate() {
    setLocating(true);
    setError(null);
    setTyped("");
    void commands
      .currentLocation()
      .then((l) => {
        if (l.lat == null || l.lng == null) throw new Error(t("Não foi possível descobrir a localização agora. Tente de novo."));
        setFound({ lat: l.lat, lng: l.lng, accuracy: l.accuracy_m ?? 0 });
      })
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setLocating(false));
  }

  function send() {
    if (!coords) return;
    setBusy(true);
    setError(null);
    void commands
      .sendLocation(chat, coords.lat, coords.lng, name.trim() || null, address.trim() || null)
      .then(onSent)
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  }

  return (
    <div role="dialog" aria-label={t("Enviar localização")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
      <div className="flex max-h-full w-full max-w-md flex-col gap-4 rounded-2xl bg-surface p-5 shadow-2xl">
        <div className="flex items-center gap-2">
          <button type="button" aria-label={t("Fechar")} className="rounded-full p-1 hover:bg-surface-2" onClick={onClose} disabled={busy}>
            <Icon name="close" size={18} />
          </button>
          <h2 className="m-0 text-base font-semibold">{t("Enviar localização")}</h2>
        </div>
        <button
          type="button"
          className="flex items-center gap-3 rounded-xl border border-border px-3 py-2.5 text-left text-sm hover:bg-surface-2 disabled:opacity-60"
          onClick={locate}
          disabled={locating || busy}
        >
          {locating ? <span className="h-5 w-5 animate-spin rounded-full border-2 border-accent border-t-transparent" /> : <Icon name="location" size={20} className="text-accent" />}
          <span className="flex min-w-0 flex-col">
            <span className="font-medium">{locating ? t("Procurando a sua localização…") : t("Usar minha localização atual")}</span>
            {found && !typed.trim() && (
              <span className="text-xs text-muted">
                {formatCoords(found)}
                {found.accuracy > 0 && ` · ${t("precisão de {0} m", { 0: Math.round(found.accuracy) })}`}
              </span>
            )}
          </span>
        </button>
        <label className="flex flex-col gap-1 text-sm">
          <span className="text-xs text-muted">{t("Ou cole coordenadas ou um link de mapa")}</span>
          <input
            value={typed}
            placeholder="-23.550500, -46.633300"
            className="rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent"
            onChange={(e) => setTyped(e.target.value)}
          />
          {typed.trim() && !coords && <span className="text-xs text-danger">{t("Não reconheci essas coordenadas.")}</span>}
        </label>
        <label className="flex flex-col gap-1 text-sm">
          <span className="text-xs text-muted">{t("Nome do lugar (opcional)")}</span>
          <input
            value={name}
            maxLength={200}
            placeholder={t("Ex.: Escritório")}
            className="rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent"
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <label className="flex flex-col gap-1 text-sm">
          <span className="text-xs text-muted">{t("Endereço (opcional)")}</span>
          <input
            value={address}
            maxLength={200}
            className="rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent"
            onChange={(e) => setAddress(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && send()}
          />
        </label>
        {error && <p className="m-0 text-xs text-danger" role="alert">{error}</p>}
        <div className="flex items-center justify-end gap-2">
          {coords && (
            <button type="button" className="mr-auto rounded-lg px-2 py-1.5 text-sm text-accent hover:bg-surface-2" onClick={() => void commands.openExternal(mapLink(coords))}>
              {t("Ver no mapa")}
            </button>
          )}
          <button type="button" className="rounded-lg px-3 py-1.5 text-sm hover:bg-surface-2" onClick={onClose} disabled={busy}>
            {t("Cancelar")}
          </button>
          <button
            type="button"
            className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-white disabled:opacity-50"
            disabled={busy || !coords}
            onClick={send}
          >
            <Icon name="send" size={16} /> {t("Enviar")}
          </button>
        </div>
      </div>
    </div>
  );
}
