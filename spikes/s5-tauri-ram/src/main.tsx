// S5 — UI mínima e representativa: lista virtualizada de conversas paginada pelo Rust.
// Os dados são SINTÉTICOS e servem só para medir custo de renderização; não é uma tela do produto.
import { StrictMode, useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Chat = { id: number; name: string; preview: string; time: string; unread: number };

const PAGE = 200;

// Diagnóstico: relata ao núcleo o boot do JS e qualquer erro não tratado.
const jsLog = (msg: string) => invoke("js_log", { msg: msg.slice(0, 300) }).catch(() => {});
window.addEventListener("error", (e) => jsLog(`error: ${e.message}`));
window.addEventListener("unhandledrejection", (e) => jsLog(`rejection: ${String(e.reason)}`));
console.log("s5 boot", typeof (window as any).__TAURI_INTERNALS__);
jsLog(`boot internals=${typeof (window as any).__TAURI_INTERNALS__}`);

function App() {
  const [total, setTotal] = useState(0);
  const [rows, setRows] = useState<Chat[]>([]);
  const [heartbeat, setHeartbeat] = useState(0);
  const ref = useRef<VirtuosoHandle>(null);
  const loading = useRef(false);

  const loadMore = useCallback(async () => {
    if (loading.current) return;
    loading.current = true;
    const page = await invoke<Chat[]>("chats_page", { offset: rows.length, limit: PAGE });
    setRows((r) => [...r, ...page]);
    loading.current = false;
  }, [rows.length]);

  useEffect(() => {
    invoke<number>("chats_total").then(setTotal);
    const un = listen<number>("core-heartbeat", (e) => setHeartbeat(e.payload));
    // Avisa o núcleo que a primeira pintura aconteceu (marca de tempo de inicialização).
    requestAnimationFrame(() => invoke("ui_ready"));
    return () => {
      un.then((f) => f());
    };
  }, []);

  // Roteiro automático: o núcleo pede para rolar a lista inteira (cenário "lista carregada").
  useEffect(() => {
    const un = listen("scroll-all", async () => {
      for (let i = 0; i < total; i += 400) {
        ref.current?.scrollToIndex({ index: i, align: "start" });
        await new Promise((r) => setTimeout(r, 60));
      }
      ref.current?.scrollToIndex({ index: 0 });
      invoke("scroll_done");
    });
    return () => {
      un.then((f) => f());
    };
  }, [total]);

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100vh", font: "14px system-ui", margin: 0 }}>
      <header style={{ padding: "8px 12px", borderBottom: "1px solid #ddd" }}>
        S5 · {rows.length}/{total} conversas carregadas · batimento do núcleo #{heartbeat}
      </header>
      <Virtuoso
        ref={ref}
        style={{ flex: 1 }}
        data={rows}
        totalCount={rows.length}
        endReached={() => rows.length < total && loadMore()}
        itemContent={(_, c) => (
          <div style={{ display: "flex", gap: 12, padding: "8px 12px", borderBottom: "1px solid #f0f0f0", height: 56, boxSizing: "border-box" }}>
            <div style={{ width: 40, height: 40, borderRadius: 20, background: `hsl(${(c.id * 47) % 360} 45% 70%)` }} />
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <strong>{c.name}</strong>
                <small>{c.time}</small>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between", color: "#666" }}>
                <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{c.preview}</span>
                {c.unread > 0 && <b>{c.unread}</b>}
              </div>
            </div>
          </div>
        )}
      />
    </div>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
