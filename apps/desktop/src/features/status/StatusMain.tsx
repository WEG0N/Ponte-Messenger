// Área principal da aba Status: o visualizador da pessoa escolhida, o editor de status ou um convite a escolher.
import { useEffect, useState } from "react";
import { commands, events, type ChannelView as Channel, type StatusOverview } from "../../lib/ipc/bindings";
import { ChannelView } from "../channels/ChannelView";
import { splitPeople } from "../../lib/statusLook";
import { Icon } from "../../ui/Icon";
import type { StatusTarget } from "./StatusList";
import { StatusComposer } from "./StatusComposer";
import { StatusViewer } from "./StatusViewer";
import { t } from "../../lib/i18n";

export function StatusMain({ target, onTarget }: { target: StatusTarget | null; onTarget: (t: StatusTarget | null) => void }) {
  const [data, setData] = useState<StatusOverview | null>(null);
  const [channels, setChannels] = useState<Channel[]>([]);

  useEffect(() => {
    const load = () => {
      void commands
        .listChannels(false)
        .then((c) => setChannels(c as Channel[]))
        .catch(() => {});
      return commands
        .statusOverview()
        .then((o) => setData(o as StatusOverview))
        .catch(() => {});
    };
    load();
    const un = events.chatsChangedEvent.listen(() => load());
    return () => {
      void un.then((f) => f());
    };
  }, []);

  if (target?.kind === "compose") {
    return <StatusComposer key={target.mode} mode={target.mode} onCancel={() => onTarget(null)} onDone={() => onTarget({ kind: "me" })} />;
  }
  if (target?.kind === "channel") {
    const ch = channels.find((c) => c.jid === target.jid);
    return ch ? <ChannelView key={ch.jid} channel={ch} onLeft={() => onTarget(null)} /> : <Empty />;
  }
  if (target && data) {
    if (target.kind === "me") {
      if (data.mine.length === 0) return <Empty />;
      return <StatusViewer key="me" jid="me" name={t("Você")} items={data.mine} mine onClose={() => onTarget(null)} onDone={() => onTarget(null)} />;
    }
    const p = data.people.find((x) => x.jid === target.jid);
    if (!p) return <Empty />;
    // Ao terminar, segue para a próxima pessoa com status não visto (como no app oficial).
    const order = splitPeople(data).recent.map((x) => x.jid);
    const nextJid = order.find((j) => j !== p.jid);
    return (
      <StatusViewer
        key={p.jid}
        jid={p.jid}
        name={p.name}
        items={p.items}
        mine={false}
        muted={p.muted}
        onClose={() => onTarget(null)}
        onDone={() => onTarget(nextJid ? { kind: "person", jid: nextJid } : null)}
      />
    );
  }
  return <Empty />;
}

function Empty() {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-3 bg-bg p-8 text-center text-muted">
      <span className="flex h-16 w-16 items-center justify-center rounded-full bg-surface-2">
        <Icon name="status" size={30} />
      </span>
      <p className="m-0 max-w-sm text-sm">{t("Escolha um contato para ver as atualizações de status, ou publique o seu.")}</p>
      <p className="m-0 text-xs">{t("Os status somem depois de 24 horas.")}</p>
    </div>
  );
}
