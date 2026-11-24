# ADR 0004 — Notificações: WinRT direto, AUMID por registro e ativador COM

**Status:** Aceito · **Data:** 23/11/2026 · **Evidência:** [S6](../../spikes/relatorios/S6-notificacoes.md)

## Contexto

O app precisa de notificações com resposta inline, marcar como lida e chamada recebida com atender/recusar,
inclusive com o WebView destruído (ADR 0002). O plugin de notificação do Tauri não cobre resposta inline nem o cenário de chamada.

## Decisão

1. O crate `notify` usa **WinRT direto** (`windows` crate: `ToastNotificationManager`, `ToastNotification`), a partir do núcleo Rust.
2. Para o app não empacotado, a identidade é um **AUMID registrado em `HKCU\Software\Classes\AppUserModelId\<AUMID>`**
   (`DisplayName`, `IconUri`), mais `SetCurrentProcessExplicitAppUserModelID`. O instalador cria o registro e o desinstalador remove.
3. Chamadas usam `scenario="incomingCall"` com toque em loop.
4. Na Fase 7, adicionar o **ativador COM** (`INotificationActivationCallback` + `CustomActivator`), para que um clique numa notificação
   abra o app mesmo depois de ele ter sido encerrado.
5. O texto digitado na resposta inline nunca vai para log.

## Alternativas consideradas

- **`tauri-plugin-notification`:** sem resposta inline nem cenário de chamada. Rejeitada para mensagens e chamadas.
- **Empacotar como MSIX só pela identidade:** desnecessário, porque o AUMID por registro funcionou no Windows 10 21H2.

## Consequências

- Validado no S6 com o usuário: a resposta inline chegou ao processo sem janela, inclusive vinda da Central de Ações, e "Atender" também chegou.
- (−) Sem o ativador COM, só funciona com o núcleo vivo. É o caso normal, porque o app fica na bandeja.
- (−) Falta validar no Windows 11 e no modo Foco.
