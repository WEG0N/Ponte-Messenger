// Cartões na bolha (C24, C25): contato compartilhado (com "Conversar" quando tem WhatsApp) e localização (com
// "Abrir no mapa", no OpenStreetMap pelo navegador).
import { commands, type Card } from "../../lib/ipc/bindings";
import { mapUrl } from "../../lib/cards";
import { t } from "../../lib/i18n";
import { Avatar } from "./Avatar";

/** Prévia de link (C19), acima do texto: miniatura, título, descrição e o site. Clicar abre no navegador. */
export function LinkPreview({ url, title, description, thumb }: { url: string; title: string; description?: string | null; thumb?: string | null }) {
  let host = url;
  try {
    host = new URL(url).hostname;
  } catch {
    /* fica o endereço inteiro */
  }
  return (
    <button
      type="button"
      className="mb-1.5 flex w-full overflow-hidden rounded-lg bg-black/5 text-left hover:bg-black/10"
      title={url}
      onClick={() => void commands.openExternal(url).catch(() => {})}
    >
      {thumb && <img src={thumb} alt="" className="h-[72px] w-[72px] shrink-0 object-cover" />}
      <span className="min-w-0 flex-1 px-2 py-1.5">
        <span className="line-clamp-2 block text-[13px] font-semibold">{title}</span>
        {description && <span className="line-clamp-2 block text-xs opacity-80">{description}</span>}
        <span className="block truncate text-[11px] opacity-60">{host}</span>
      </span>
    </button>
  );
}

export function CardBlock({ card, onOpenChat }: { card: Card; onOpenChat?: (jid: string) => void }) {
  if (card.kind === "link") return null;
  if (card.kind === "location") {
    const url = mapUrl(card.lat_e6, card.lng_e6);
    return (
      <div className="flex min-w-[220px] flex-col gap-1.5">
        <div className="flex items-start gap-2">
          <span className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-accent-soft text-accent" aria-hidden>
            📍
          </span>
          <span className="min-w-0">
            <span className="block font-medium">{card.name ?? (card.live ? t("Localização em tempo real") : t("Localização"))}</span>
            {card.address && <span className="block text-xs opacity-80">{card.address}</span>}
            <span className="block text-xs opacity-70">
              {(card.lat_e6 / 1e6).toFixed(5)}, {(card.lng_e6 / 1e6).toFixed(5)}
            </span>
            {card.live && <span className="block text-xs opacity-70">{t("Última posição recebida; acompanhe ao vivo no celular.")}</span>}
          </span>
        </div>
        <button
          type="button"
          className="self-start rounded-lg px-2 py-1 text-xs font-medium text-accent hover:bg-black/5"
          onClick={() => void commands.openExternal(url).catch(() => {})}
        >
          {t("Abrir no mapa")}
        </button>
      </div>
    );
  }
  return (
    <div className="flex min-w-[220px] flex-col gap-1">
      {card.contacts.map((c, i) => {
        const wa = c.phones.find((p) => p.wa)?.wa ?? null;
        return (
          <div key={i} className="flex items-center gap-2 rounded-lg py-1">
            <Avatar id={wa ?? c.name} name={c.name} size={36} />
            <span className="min-w-0 flex-1">
              <span className="block truncate font-medium">{c.name}</span>
              {c.phones[0] && <span className="block truncate text-xs opacity-75">{c.phones[0].number}</span>}
            </span>
            {wa && onOpenChat && (
              <button type="button" className="shrink-0 rounded-lg px-2 py-1 text-xs font-medium text-accent hover:bg-black/5" onClick={() => onOpenChat(wa)}>
                {t("Conversar")}
              </button>
            )}
          </div>
        );
      })}
    </div>
  );
}

