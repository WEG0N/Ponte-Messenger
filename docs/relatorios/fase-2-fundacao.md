# Fase 2 — Fundação: relatório de encerramento

**Data:** 24/11/2026 · **Situação:** concluída localmente. O CI no GitHub está bloqueado pelo faturamento da conta (§3).

## 1. O que foi entregue

| Componente | Conteúdo | Testes |
|---|---|---|
| Workspace | Cargo workspace (`crates/*`, `apps/desktop/src-tauri`), toolchain 1.100.0 fixada, LF obrigatório (`.gitattributes`), lints | — |
| `ponte-core-domain` | `Jid`, `ConnectionState`, `DomainEvent`, `PairingSecret`. O `Debug` nunca mostra número nem segredo | 3 |
| `ponte-telemetry` | `tracing` com **redação obrigatória** (JIDs, telefones com ou sem separadores, e-mails, segredos longos) e `masked()` com sal por execução | 3 (inclui teste ponta a ponta do subscriber) |
| `ponte-security` | Chave mestra de 32 bytes selada com **DPAPI**, `PRAGMA key` do SQLCipher, subchaves por **HKDF-SHA256 (RustCrypto)** | 5 |
| `ponte-store` | `app.db` com SQLCipher: **valida a chave antes do pool** (chave errada falha em < 2 s), logs do SQLCipher silenciados, WAL aplicado uma vez, pool sob demanda, migrações embutidas | 4 (abrir/migrar/reabrir, reabrir < 250 ms com WAL, chave errada rápida, nenhum texto em claro no disco) |
| `ponte-wa-adapter` | Trait **`WaEngine`** (camada anti-corrupção), teste de contrato reutilizável, `protocol.db` da biblioteca sobre SQLCipher com validação rápida | 2 |
| `ponte-wa-engine-sim` | Motor simulado com roteiros `linked`, `pairing_then_connected` e `flaky_network`; passa no contrato | 3 |
| `ponte-desktop` | Tauri 2: núcleo sobe antes da janela; bandeja (Mostrar/Sair); fechar **destrói o WebView**; instância única; **IPC tipado** (tauri-specta) com bindings TS gerados; tela de status real, sem botões decorativos; modo de fumaça | 1 (bindings) |
| Frontend | React 19 + Tailwind 4, tokens de design próprios (claro/escuro), rótulos em pt-BR | 2 (Vitest) |
| Ferramentas | `dev-env.ps1`, `fetch-vendor.ps1` (commit fixado + verificação de proveniência AGPL/Signal), `smoke.ps1`, `measure-tree.ps1` | — |
| CI | `.github/workflows/ci.yml` (Windows): proveniência, cargo-deny, fmt, clippy, frontend, testes, bindings atualizados, build release, fumaça | — |
| Política de dependências | `deny.toml`: só licenças permissivas; registros e git desconhecidos proibidos | — |

## 2. Problemas encontrados e corrigidos na fase

1. **SHA-256 escrito à mão** para derivar subchaves. Isso violava a regra de não implementar criptografia própria.
   Foi trocado por HKDF-SHA256 da RustCrypto (`hkdf` + `sha2`).
2. **Testes do app não iniciavam** (`STATUS_ENTRYPOINT_NOT_FOUND`): o manifesto do Windows (Common Controls v6) só ia para os binários.
   Agora o `build.rs` embute o manifesto em **todos** os alvos, inclusive testes.
3. **tauri-specta rc.29:** comandos com `Result` lançam exceção no erro (não retornam `{status, data}`). O frontend foi ajustado.
4. **Ordem de build:** `generate_context!` exige o `dist/`. A ordem é: bindings, depois `npm run build`, depois testes e release.
5. **`cargo fmt --all`** desce nas dependências de caminho (vendor) e estoura a pilha do rustfmt. O CI formata pacote a pacote.
6. **OpenSSL recompilado por perfil:** uma vez para testes e outra para release (~30 min cada). Registrado no ADR 0008; o cache do CI guarda os dois.
7. **Erro de tipo no `store`** (conexão do pool contra conexão direta), corrigido.
8. **Arranque lento (1ª pintura de 2,2–3,3 s).** Os marcos de tempo mostraram duas causas no Ponte, as duas corrigidas:
   - Cada conexão do pool aplicava `journal_mode = WAL` antes de `busy_timeout`, e as conexões disputavam a trava. Chave + banco caíram de ~470 ms para 35–69 ms.
   - Os comandos IPC rodavam na thread principal. Agora são assíncronos.
   - Uma terceira causa é **externa**: o WebView2 Runtime atualizou de 157 para 158 entre os dias, e criar a janela passou a levar ~0,9–1,2 s.
     O protótipo S5, sem nenhuma mudança, piorou do mesmo jeito (0,8 para 1,5–1,7 s).
9. **`smoke.ps1` mostrava 0 MB:** o `Measure-Object` com bloco de script não funciona no PowerShell 5.1. Corrigido.
10. **Clippy:** `unwrap` liberado só em testes (`clippy.toml`), um `if` simplificado e uma dependência sem uso removida.

## 3. Critérios de aceitação da Fase 2 (análise, §12)

| Critério | Situação |
|---|---|
| CI verde no Windows | ⚠️ todos os passos do CI rodaram **localmente** e passaram (fmt, clippy, testes, frontend, release, fumaça). No GitHub, o job **não iniciou**: "recent account payments have failed or your spending limit needs to be increased" (faturamento da conta) |
| Build reproduzível | ✅ toolchain, commit do vendor e lockfiles fixados; `fetch-vendor.ps1` verifica o commit |
| App abre janela dentro do orçamento de RAM | ✅ 76–78 MB de memória privada (orçamento 130 MB) |
| Logs passam no teste de PII | ✅ `ponte-telemetry` (3 testes, inclusive ponta a ponta) |
| Tipos IPC gerados automaticamente | ✅ `bindings.ts` gerado pelo teste; o CI falha se estiver desatualizado |
| Testes automatizados | ✅ 21 testes Rust + 2 do frontend, todos aprovados; clippy sem avisos |

## 4. Medições (fumaça)

`tools/smoke.ps1` sobre o release (motor simulado), 3 execuções, com WebView2 158:

| Execução | 1ª pintura | Memória privada (pico, 7 processos) | Banco |
|---|---|---|---|
| 1 | 2 337 ms | 78,2 MB | cifrado ✅ |
| 2 | 1 515 ms | 75,8 MB | cifrado ✅ |
| 3 | 1 750 ms | 78,0 MB | cifrado ✅ |

Marcos do arranque (execução quente): núcleo 20 ms → chave e banco 66 ms → bandeja 97 ms → **janela criada 1 096 ms**
(WebView2) → página carregada 1 195 ms → **1ª pintura 1 626 ms**.

Meta da arquitetura: 1ª pintura ≤ 1,5 s. **Ainda não atingida:** 1,5–1,75 s a quente e 2,3 s na 1ª execução.
Ficam para a Fase 13 dois pontos de otimização:
- a criação da janela pelo WebView2 (~1 s; testar o ambiente WebView2 criado em paralelo com o núcleo);
- ~430 ms entre a página carregada e a 1ª pintura do React.

## 5. Fora do escopo desta fase (por desenho)

- Motor real sobre o whatsapp-rust: Fase 3 (autenticação e sessão).
- Notificações (crate `notify`): Fase 7, a partir do protótipo S6.
- Instalador: Fase 14. Nesta fase, `tauri build --no-bundle`.
