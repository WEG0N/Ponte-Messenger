# S6 — Notificações nativas acionáveis sem janela

**Resultado: ✅ VIÁVEL** · 23/11/2026 · Windows 10 IoT Enterprise LTSC 2021 (10.0.19044)

## Pergunta

O núcleo Rust, **sem nenhuma janela nem WebView** (app na bandeja), consegue mostrar notificações nativas
do Windows com resposta inline e botões, e receber a ação do usuário?

## Como foi testado

- Protótipo: [`spikes/s6-toast`](../s6-toast/src/main.rs), um executável Rust sem janela que usa só WinRT
  (`windows` 0.62: `ToastNotificationManager`, `ToastNotification`).
- Identidade de app não empacotado: AUMID `Ponte.Spike.S6` registrado em
  `HKCU\Software\Classes\AppUserModelId\Ponte.Spike.S6` (`DisplayName`, `IconUri`), mais
  `SetCurrentProcessExplicitAppUserModelID`. Não usa atalho no menu Iniciar nem MSIX.
- Roteiro interativo, executado pelo usuário na máquina real:
  1. Toast de mensagem com campo de texto, "Responder" e "Marcar como lida".
  2. Toast de chamada (`scenario="incomingCall"`, toque `Notification.Looping.Call` em loop) com "Atender" e "Recusar".
- Os logs registram só o **tamanho** do texto respondido, nunca o conteúdo (regra de logs sem dados privados).

## Evidências

`spikes/s6-toast/logs/s6-events.jsonl` (2ª execução):

```
{"event":"dismissed","tag":"msg","reason":2}                      ← expirou da tela e foi para a Central de Ações
{"event":"activated","tag":"msg","args":"action=reply","reply_chars":2}
{"event":"activated","tag":"call","args":"action=accept","reply_chars":-1}
```

Saída: `[PASSOU] resposta inline recebida pelo processo`, `[PASSOU] ação da chamada recebida pelo processo`, `RESULTADO S6: VIÁVEL`.

Na 1ª execução, o toast expirou e o usuário o removeu sem responder (`reason: 2` = TimedOut). Ela não conta como falha
do mecanismo, mas mostra um comportamento a tratar no produto (ver "Implicações").

## Resultados

| Verificação | Resultado |
|---|---|
| AUMID por registro (sem atalho, sem MSIX) aceito pelo Windows | ✅ |
| Toast exibido por processo sem janela | ✅ |
| Resposta inline chega ao processo com o texto | ✅ (2 caracteres recebidos) |
| Resposta feita **pela Central de Ações**, depois de o toast expirar da tela | ✅ |
| Toast de chamada com toque em loop e botões | ✅ ("Atender" recebido) |
| Binário | 290 KB, compilação sem avisos |

## Limitações encontradas

1. **Ativação só com o processo vivo.** O evento `Activated` chega porque o processo continua rodando. Para que um clique
   numa notificação antiga **abra o app quando ele estiver fechado**, falta o ativador COM
   (`INotificationActivationCallback` + `CustomActivator` com CLSID no registro). No Ponte, o núcleo fica sempre na bandeja,
   então o caminho testado cobre o uso normal. O ativador COM entra na Fase 7 para o caso de o app ter sido encerrado.
2. **Toast de mensagem some em ~5 s.** É o padrão do Windows. Para chamadas, o `scenario="incomingCall"` mantém o toast na tela até a ação.
3. **Testado só no Windows 10 21H2.** O Windows 11 usa o mesmo mecanismo, mas precisa ser revalidado na Fase 7.
4. **Não testado:** modo Foco/Não perturbe (o toast de chamada deve furar o modo "só prioridades" se o app estiver na lista)
   e ícone/imagem do contato no toast (`appLogoOverride`).

## Implicações para a arquitetura

- **Confirma** a decisão de destruir o WebView na bandeja: notificações e chamadas recebidas não dependem dele.
- O crate `notify` do Ponte usa WinRT direto (`windows` crate), não o plugin de notificação do Tauri, que não cobre resposta inline nem cenário de chamada.
- O instalador (Fase 14) registra o AUMID e o ativador COM, e o desinstalador remove os dois.
  `s6-toast.exe --cleanup` já remove o registro usado no teste.

## Conclusão

**Viável.** O mecanismo funciona como a arquitetura previa, sem MSIX e sem janela. O único complemento necessário
(o ativador COM para ativação "a frio") é conhecido e está documentado pela Microsoft.
