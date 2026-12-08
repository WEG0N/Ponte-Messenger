// Dados do contato (E04) e galeria da conversa (D15): foto, nome, número e recado; mídia, documentos e links
// trocados; grupos em comum; bloquear. Abre clicando no nome no topo da conversa 1:1.
import { useEffect, useState } from "react";
import { commands, type ContactInfo, type GalleryEntry, type GalleryTab } from "../../lib/ipc/bindings";
import { errorText, t } from "../../lib/i18n";
import { formatChatTime, formatSize } from "../../lib/format";
import { docPreviewKind, firstLink } from "../../lib/gallery";
import { Icon } from "../../ui/Icon";
import { Avatar } from "./Avatar";
import { ChatTimerSetting } from "./ChatTimer";
import { DndException } from "./DndException";
import { codeGroups, SECURITY_CODE_READY } from "../../lib/securityCode";

/** Código de segurança (E07): para comparar com o celular do contato. */
function SecurityCode({ jid }: { jid: string }) {
  const [code, setCode] = useState<string | null | undefined>(undefined);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open || code !== undefined) return;
    void commands.securityCode(jid).then(setCode, () => setCode(null));
  }, [open, code, jid]);
  const groups = code ? codeGroups(code) : [];
  return (
    <section className="flex flex-col gap-2">
      <button type="button" aria-expanded={open} className="flex items-center gap-2 self-start rounded-lg px-2 py-1.5 text-sm hover:bg-surface-2" onClick={() => setOpen((o) => !o)}>
        <Icon name="lock" size={16} /> {t("Código de segurança")}
      </button>
      {open && (
        <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
          {code === undefined ? (
            <span className="text-muted">{t("Calculando…")}</span>
          ) : groups.length === 0 ? (
            <span className="text-muted">{t("Ainda não há uma conversa cifrada com esta pessoa. Troque uma mensagem e volte aqui.")}</span>
          ) : (
            <>
              <div className="grid grid-cols-4 gap-x-4 gap-y-1 font-mono text-base tracking-wider" aria-label={t("Código de segurança")}>
                {groups.map((g, i) => (
                  <span key={i}>{g}</span>
                ))}
              </div>
              <p className="m-0 text-xs text-muted">
                {t("Compare com o código no celular da outra pessoa. Se forem iguais, as mensagens entre vocês estão cifradas de ponta a ponta com as chaves certas.")}
              </p>
            </>
          )}
        </div>
      )}
    </section>
  );
}

/** Galeria da conversa: abas Mídia, Documentos e Links, com "carregar mais". */
export function Gallery({ chat }: { chat: string }) {
  const [tab, setTab] = useState<GalleryTab>("media");
  const [items, setItems] = useState<GalleryEntry[] | null>(null);
  const [more, setMore] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [previewing, setPreviewing] = useState<string | null>(null);
  // Prévia de documento: a 1ª página do PDF (desenhada pelo Windows) ou a imagem; baixa se ainda não baixou.
  const preview = (d: GalleryEntry) => {
    const kind = docPreviewKind(d.name);
    if (!kind) return;
    setPreviewing(d.id);
    setError(null);
    const get = kind === "pdf" ? commands.documentPreview(chat, d.id) : commands.mediaUrl(chat, d.id);
    void get
      .then((u) => (u ? setOpen(u) : setError(t("Não há prévia para este documento."))))
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setPreviewing(null));
  };
  const load = (before: number | null, add: boolean) =>
    void commands
      .chatGallery(chat, tab, before)
      .then((l) => {
        setItems((old) => (add && old ? [...old, ...l] : l));
        setMore(l.length >= 60);
      })
      .catch((e: unknown) => setError(errorText(e)));
  useEffect(() => {
    setItems(null);
    load(null, false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chat, tab]);
  const tabs: { id: GalleryTab; label: string }[] = [
    { id: "media", label: t("Mídia") },
    { id: "docs", label: t("Documentos") },
    { id: "links", label: t("Links") },
  ];
  return (
    <div className="flex flex-col gap-2">
      <div className="flex gap-1" role="tablist" aria-label={t("Mídia, links e documentos")}>
        {tabs.map((x) => (
          <button key={x.id} type="button" role="tab" aria-selected={tab === x.id} className={`flex-1 rounded-lg px-2 py-1 text-xs ${tab === x.id ? "bg-accent-soft font-medium" : "hover:bg-surface-2"}`} onClick={() => setTab(x.id)}>
            {x.label}
          </button>
        ))}
      </div>
      {items?.length === 0 && <p className="m-0 py-3 text-center text-xs text-muted">{t("Nada por aqui ainda.")}</p>}
      {tab === "media" && items && (
        <div className="grid grid-cols-3 gap-1">
          {items.map((m) => (
            <button key={m.id} type="button" aria-label={m.kind === "video" ? t("Vídeo") : t("Foto")} title={formatChatTime(m.ts_ms)} className="relative aspect-square overflow-hidden rounded-md bg-surface-2" onClick={() => m.url && setOpen(m.url)}>
              {(m.kind === "image" ? (m.url ?? m.thumb) : m.thumb) && <img src={(m.kind === "image" ? (m.url ?? m.thumb) : m.thumb) ?? ""} alt="" className="h-full w-full object-cover" />}
              {m.kind === "video" && <span className="absolute inset-0 flex items-center justify-center text-white drop-shadow">▶</span>}
            </button>
          ))}
        </div>
      )}
      {tab === "docs" &&
        items?.map((d) => (
          <div key={d.id} className="flex items-center gap-2 rounded-lg bg-surface-2 px-2 py-1.5 text-sm">
            {d.thumb ? <img src={d.thumb} alt="" className="h-10 w-8 shrink-0 rounded object-cover" /> : <Icon name="attach" size={16} />}
            <span className="min-w-0 flex-1 truncate">{d.name ?? t("Documento")}</span>
            <span className="shrink-0 text-xs text-muted">{formatSize(d.size)}</span>
            {docPreviewKind(d.name) && (
              <button type="button" disabled={previewing !== null} className="shrink-0 rounded-md px-1.5 py-0.5 text-xs font-medium text-accent hover:bg-surface disabled:opacity-60" onClick={() => preview(d)}>
                {previewing === d.id ? t("Abrindo…") : t("Ver")}
              </button>
            )}
          </div>
        ))}
      {tab === "links" &&
        items?.map((l) => {
          const url = firstLink(l.body ?? "");
          return (
            <div key={l.id} className="flex flex-col gap-0.5 rounded-lg bg-surface-2 px-2 py-1.5 text-sm">
              {url && (
                <a href={url} className="truncate text-accent underline" onClick={(e) => (e.preventDefault(), void commands.openExternal(url).catch(() => {}))}>
                  {url}
                </a>
              )}
              <span className="line-clamp-2 text-xs text-muted">{l.body}</span>
            </div>
          );
        })}
      {more && items && (
        <button type="button" className="self-center rounded-lg px-2 py-1 text-xs hover:bg-surface-2" onClick={() => load(items[items.length - 1]?.ts_ms ?? null, true)}>
          {t("Carregar mais")}
        </button>
      )}
      {error && <p className="m-0 text-xs text-danger">{error}</p>}
      {open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-6" onClick={() => setOpen(null)} role="dialog" aria-label={t("Prévia")}>
          <img src={open} alt="" className="max-h-full max-w-full rounded bg-white object-contain" />
        </div>
      )}
    </div>
  );
}

export function ContactPanel({ jid, onClose, onOpenChat }: { jid: string; onClose: () => void; onOpenChat: (jid: string) => void }) {
  const [info, setInfo] = useState<ContactInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [blocking, setBlocking] = useState(false);
  const [reporting, setReporting] = useState(false);
  const [reported, setReported] = useState(false);
  // Salvar ou renomear o contato (E06).
  const [naming, setNaming] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const load = () => void commands.contactInfo(jid).then(setInfo).catch((e: unknown) => setError(errorText(e)));
  useEffect(() => {
    setInfo(null);
    setNaming(null);
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [jid]);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [onClose]);
  return (
    <aside aria-label={t("Dados do contato")} className="anim-panel flex w-[340px] shrink-0 flex-col overflow-y-auto border-l border-border bg-surface">
      <header className="flex items-center gap-2 px-4 py-3">
        <button type="button" aria-label={t("Fechar")} className="rounded-full p-1 hover:bg-surface-2" onClick={onClose}>
          <Icon name="close" size={18} />
        </button>
        <span className="font-medium">{t("Dados do contato")}</span>
      </header>
      {!info ? (
        <p className="px-4 text-sm text-muted">{error ?? t("Carregando…")}</p>
      ) : (
        <div className="flex flex-col gap-4 px-4 pb-6">
          <div className="flex flex-col items-center gap-1 text-center">
            <Avatar id={info.jid} name={info.name} size={96} />
            {naming == null ? (
              <>
                <div className="mt-2 text-lg font-semibold">{info.name}</div>
                <div className="text-sm text-muted">{info.phone}</div>
                <button type="button" className="mt-1 rounded-lg px-2 py-1 text-xs text-accent hover:bg-surface-2" onClick={() => setNaming(info.name === info.phone ? "" : info.name)}>
                  {info.name === info.phone ? t("Salvar como contato") : t("Editar nome")}
                </button>
              </>
            ) : (
              <form
                className="mt-2 flex w-full flex-col gap-2"
                onSubmit={(e) => {
                  e.preventDefault();
                  setSaving(true);
                  setError(null);
                  void commands
                    .saveContact(jid, naming)
                    .then(() => {
                      setNaming(null);
                      load();
                    })
                    .catch((err: unknown) => setError(errorText(err)))
                    .finally(() => setSaving(false));
                }}
              >
                <input
                  autoFocus
                  maxLength={100}
                  aria-label={t("Nome do contato")}
                  placeholder={t("Nome do contato")}
                  className="rounded-lg border border-border bg-surface-2 px-3 py-2 text-sm outline-none focus:border-accent"
                  value={naming}
                  onChange={(e) => setNaming(e.target.value)}
                  onKeyDown={(e) => e.key === "Escape" && setNaming(null)}
                />
                <p className="m-0 text-xs text-muted">{t("O nome também vai para a agenda do celular.")}</p>
                <div className="flex justify-end gap-2">
                  <button type="button" className="rounded-lg px-3 py-1.5 text-sm hover:bg-surface-2" onClick={() => setNaming(null)}>
                    {t("Cancelar")}
                  </button>
                  <button type="submit" disabled={saving || !naming.trim()} className="rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-on-accent disabled:opacity-50">
                    {t("Salvar")}
                  </button>
                </div>
                {error && <p className="m-0 text-xs text-danger">{error}</p>}
              </form>
            )}
          </div>
          {info.business && (
            <section className="flex flex-col gap-1 rounded-xl bg-surface-2 p-3 text-sm" aria-label={t("Conta comercial")}>
              <div className="text-xs font-semibold text-accent">{t("Conta comercial")}</div>
              {info.business.categories.length > 0 && <div className="text-xs text-muted">{info.business.categories.join(" · ")}</div>}
              {info.business.description && <p className="m-0 whitespace-pre-wrap">{info.business.description}</p>}
              {info.business.address && (
                <div>
                  <span className="text-xs text-muted">{t("Endereço:")}</span> {info.business.address}
                </div>
              )}
              {info.business.email && (
                <div>
                  <span className="text-xs text-muted">{t("E-mail:")}</span> {info.business.email}
                </div>
              )}
              {info.business.websites.map((w) => (
                <button key={w} type="button" className="self-start truncate text-left text-accent hover:underline" onClick={() => void commands.openExternal(w).catch(() => {})}>
                  {w}
                </button>
              ))}
            </section>
          )}
          <section className="rounded-xl bg-surface-2 p-3 text-sm">
            <div className="text-xs text-muted">{t("Recado")}</div>
            <div>{info.about ?? t("Sem recado ou não visível")}</div>
          </section>
          <ChatTimerSetting chat={info.jid} canEdit />
          <section className="rounded-xl bg-surface-2 p-3">
            <DndException jid={info.jid} />
          </section>
          {SECURITY_CODE_READY && <SecurityCode jid={info.jid} />}
          <section className="flex flex-col gap-2">
            <div className="text-xs font-semibold uppercase tracking-wide text-muted">{t("Mídia, links e documentos")}</div>
            <Gallery chat={info.jid} />
          </section>
          {info.groups.length > 0 && (
            <section className="flex flex-col gap-1">
              <div className="text-xs font-semibold uppercase tracking-wide text-muted">{t("{0} grupos em comum", { 0: info.groups.length })}</div>
              {info.groups.map((g) => (
                <button key={g.jid} type="button" className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-left text-sm hover:bg-surface-2" onClick={() => onOpenChat(g.jid)}>
                  <Avatar id={g.jid} name={g.title} size={28} />
                  <span className="truncate">{g.title}</span>
                </button>
              ))}
            </section>
          )}
          <button
            type="button"
            disabled={blocking}
            className="flex items-center gap-2 self-start rounded-lg px-2 py-1.5 text-sm text-danger hover:bg-surface-2 disabled:opacity-50"
            onClick={() => {
              setBlocking(true);
              void commands
                .setBlocked(info.jid, true)
                .then(onClose)
                .catch((e: unknown) => setError(errorText(e)))
                .finally(() => setBlocking(false));
            }}
          >
            <Icon name="ban" size={16} /> {t("Bloquear {0}", { 0: info.name })}
          </button>
          {reported ? (
            <p className="m-0 px-2 text-xs text-muted" role="status">{t("Denúncia enviada.")}</p>
          ) : !reporting ? (
            <button type="button" className="flex items-center gap-2 self-start rounded-lg px-2 py-1.5 text-sm text-danger hover:bg-surface-2" onClick={() => setReporting(true)}>
              <Icon name="alert" size={16} /> {t("Denunciar {0}", { 0: info.name })}
            </button>
          ) : (
            <div className="flex flex-col gap-2 rounded-xl bg-surface-2 p-3 text-sm">
              <p className="m-0">{t("As últimas mensagens dele vão para análise do WhatsApp. Ninguém é avisado.")}</p>
              <div className="flex flex-wrap justify-end gap-2">
                <button type="button" className="rounded-lg px-3 py-1.5 hover:bg-surface" onClick={() => setReporting(false)}>
                  {t("Cancelar")}
                </button>
                {[false, true].map((block) => (
                  <button
                    key={String(block)}
                    type="button"
                    className="rounded-lg bg-danger px-3 py-1.5 font-medium text-white"
                    onClick={() => {
                      setReporting(false);
                      void commands
                        .report(info.jid, null, "contact", block)
                        .then(() => (block ? onClose() : setReported(true)))
                        .catch((e: unknown) => setError(errorText(e)));
                    }}
                  >
                    {block ? t("Denunciar e bloquear") : t("Denunciar")}
                  </button>
                ))}
              </div>
            </div>
          )}
          {error && <p className="m-0 text-xs text-danger">{error}</p>}
        </div>
      )}
    </aside>
  );
}
