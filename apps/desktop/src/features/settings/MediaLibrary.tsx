// Galeria geral de mídia (Armazenamento > Ver arquivos): tudo o que está baixado neste computador, de todas as
// conversas, por tipo, pelos maiores ou pelos mais recentes. Dá para escolher vários e liberar o espaço; só sai o que
// pode ser baixado de novo do WhatsApp (o resto é a única cópia e fica marcado).
import { useEffect, useMemo, useState } from "react";
import { commands, type LibraryItem } from "../../lib/ipc/bindings";
import { formatChatTime, formatSize } from "../../lib/format";
import { KIND_LABEL } from "../../lib/storage";
import { errorText, plural, t } from "../../lib/i18n";
import { Icon } from "../../ui/Icon";

const KINDS: { id: string | null; label: string }[] = [
  { id: null, label: t("Tudo") },
  { id: "image", label: t("Fotos") },
  { id: "video", label: t("Vídeos") },
  { id: "document", label: t("Documentos") },
  { id: "audio", label: t("Áudios") },
  { id: "voice_note", label: t("Mensagens de voz") },
  { id: "sticker", label: t("Figurinhas") },
];

const key = (i: LibraryItem) => `${i.chat}\u0001${i.id}`;

export function MediaLibrary({ onClose, onChanged }: { onClose: () => void; onChanged: () => void }) {
  const [kind, setKind] = useState<string | null>(null);
  const [biggest, setBiggest] = useState(true);
  const [items, setItems] = useState<LibraryItem[] | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = () => {
    setItems(null);
    void commands
      .mediaLibrary(kind, biggest)
      .then(setItems)
      .catch((e: unknown) => setError(errorText(e)));
  };
  useEffect(load, [kind, biggest]);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [onClose]);
  const chosen = useMemo(() => (items ?? []).filter((i) => picked.has(key(i))), [items, picked]);
  const chosenBytes = chosen.reduce((s, i) => s + (i.bytes ?? 0), 0);
  const toggle = (i: LibraryItem) =>
    setPicked((p) => {
      const n = new Set(p);
      if (n.has(key(i))) n.delete(key(i));
      else n.add(key(i));
      return n;
    });
  const free = () => {
    setBusy(true);
    setError(null);
    void commands
      .freeMedia(chosen.map((i) => [i.chat, i.id] as [string, string]))
      .then((n) => {
        setNote(plural(n, "{n} arquivo liberado.", "{n} arquivos liberados."));
        setPicked(new Set());
        onChanged();
        load();
      })
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4" onMouseDown={onClose}>
      <div
        role="dialog"
        aria-label={t("Arquivos neste computador")}
        className="flex h-[85vh] w-[56rem] max-w-full flex-col overflow-hidden rounded-2xl border border-border bg-surface shadow-2xl"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <header className="flex items-center gap-3 border-b border-border px-5 py-3">
          <h2 className="m-0 flex-1 text-base font-semibold">{t("Arquivos neste computador")}</h2>
          <select
            aria-label={t("Ordem")}
            className="rounded-lg border border-border bg-surface px-2 py-1 text-xs"
            value={biggest ? "size" : "date"}
            onChange={(e) => setBiggest(e.target.value === "size")}
          >
            <option value="size">{t("Maiores primeiro")}</option>
            <option value="date">{t("Mais recentes primeiro")}</option>
          </select>
          <button type="button" aria-label={t("Fechar")} className="rounded-full p-1.5 text-muted hover:bg-surface-2" onClick={onClose}>
            <Icon name="close" size={18} />
          </button>
        </header>
        <div className="flex flex-wrap gap-1 px-5 py-2" role="radiogroup" aria-label={t("Tipo")}>
          {KINDS.map((k) => (
            <button
              key={k.id ?? "all"}
              type="button"
              role="radio"
              aria-checked={kind === k.id}
              className={`rounded-full px-3 py-1 text-xs ${kind === k.id ? "bg-accent text-on-accent" : "bg-surface-2 hover:bg-accent-soft"}`}
              onClick={() => {
                setKind(k.id);
                setPicked(new Set());
              }}
            >
              {k.label}
            </button>
          ))}
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-3">
          {!items && <p className="text-sm text-muted">{error ?? t("Carregando…")}</p>}
          {items?.length === 0 && <p className="text-sm text-muted">{t("Nada baixado deste tipo.")}</p>}
          <div className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-2">
            {items?.map((i) => {
              const on = picked.has(key(i));
              const img = i.url ?? (i.thumb ? `data:image/jpeg;base64,${i.thumb}` : null);
              return (
                <button
                  key={key(i)}
                  type="button"
                  aria-pressed={on}
                  disabled={!i.refetchable}
                  title={i.refetchable ? undefined : t("Só existe neste computador: não dá para baixar de novo, por isso não sai daqui.")}
                  className={`flex flex-col overflow-hidden rounded-xl border-2 text-left text-xs ${on ? "border-accent" : "border-border"} ${i.refetchable ? "hover:border-accent/60" : "opacity-60"}`}
                  onClick={() => toggle(i)}
                >
                  <span className="relative flex aspect-[4/3] w-full items-center justify-center bg-surface-2 text-muted">
                    {img ? <img src={img} alt="" className="h-full w-full object-cover" /> : <span className="px-2 text-center">{i.name ?? KIND_LABEL[i.kind] ?? i.kind}</span>}
                    {on && (
                      <span className="absolute right-1.5 top-1.5 rounded-full bg-accent p-0.5 text-on-accent">
                        <Icon name="check" size={14} />
                      </span>
                    )}
                    {!i.refetchable && (
                      <span className="absolute left-1.5 top-1.5 rounded-full bg-surface/90 p-0.5">
                        <Icon name="lock" size={12} />
                      </span>
                    )}
                  </span>
                  <span className="flex flex-col gap-0.5 p-2">
                    <span className="truncate font-medium">{i.chat_title}</span>
                    <span className="text-muted">
                      {formatSize(i.bytes)} · {formatChatTime(i.ts_ms)}
                    </span>
                  </span>
                </button>
              );
            })}
          </div>
        </div>
        <footer className="flex items-center gap-3 border-t border-border px-5 py-3 text-sm">
          <span className="min-w-0 flex-1 text-muted">
            {note ?? (chosen.length > 0 ? t("{0} escolhidos · {1}", { 0: chosen.length, 1: formatSize(chosenBytes) }) : t("Escolha os arquivos para liberar espaço. Eles continuam no WhatsApp e podem ser baixados de novo."))}
            {error && <span className="block text-danger">{error}</span>}
          </span>
          <button
            type="button"
            disabled={busy || chosen.length === 0}
            className="rounded-lg bg-danger px-4 py-1.5 text-sm font-medium text-white disabled:opacity-40"
            onClick={free}
          >
            {t("Liberar espaço")}
          </button>
        </footer>
      </div>
    </div>
  );
}
