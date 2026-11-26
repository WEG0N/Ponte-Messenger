// Novo grupo (F01): nome e participantes escolhidos nos contatos. Quem a privacidade não deixou adicionar
// aparece no fim, com a sugestão de mandar o link de convite.
import { useState } from "react";
import { commands, type ChatSummary, type RefusedMember } from "../../lib/ipc/bindings";
import { AddMembersDialog } from "./AddMembersDialog";
import { t } from "../../lib/i18n";

export function NewGroupDialog({ onClose, onCreated }: { onClose: () => void; onCreated: (c: ChatSummary) => void }) {
  const [subject, setSubject] = useState("");
  const [refused, setRefused] = useState<{ chat: ChatSummary; list: RefusedMember[] } | null>(null);

  if (refused) {
    return (
      <div role="dialog" aria-label={t("Grupo criado")} className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6">
        <div className="flex w-full max-w-sm flex-col gap-3 rounded-2xl bg-surface p-5 text-sm shadow-2xl">
          <p className="m-0 text-base font-medium">{t("Grupo criado")}</p>
          <p className="m-0 text-muted">{t("Algumas pessoas não puderam ser adicionadas:")}</p>
          <ul className="m-0 list-disc pl-5 text-muted">
            {refused.list.map((r) => (
              <li key={r.jid}>
                +{r.jid.split("@")[0]}: {r.reason}
              </li>
            ))}
          </ul>
          <div className="flex justify-end">
            <button type="button" className="rounded-lg bg-accent px-3 py-1.5 font-medium text-on-accent" onClick={() => onCreated(refused.chat)}>
              {t("Abrir o grupo")}
            </button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <AddMembersDialog
      title={t("Novo grupo")}
      actionLabel={t("Criar grupo")}
      existing={[]}
      ready={subject.trim().length > 0}
      onClose={onClose}
      header={
        <label className="flex flex-col gap-1 text-sm">
          <span className="text-xs font-medium text-muted">{t("Nome do grupo")}</span>
          <input
            autoFocus
            maxLength={100}
            placeholder={t("Ex.: Família, Trabalho…")}
            className="rounded-lg border border-border bg-surface-2 px-3 py-2 outline-none focus:border-accent"
            value={subject}
            onChange={(e) => setSubject(e.target.value)}
          />
        </label>
      }
      onAdd={async (jids) => {
        const r = await commands.createGroup(subject, jids);
        if (r.refused.length > 0) setRefused({ chat: r.chat, list: r.refused });
        else onCreated(r.chat);
      }}
    />
  );
}
