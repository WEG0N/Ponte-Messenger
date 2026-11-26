# Ponte — Arquitetura definitiva

> Versão 1.0 · 23/11/2026 · **Aprovada em 23/11/2026** (ADRs 0001–0009 e roadmap revisado). Resultado da Fase 1.
> Substitui as partes correspondentes de [01-analise-tecnica.md](01-analise-tecnica.md). A análise continua valendo como histórico.
> Decisões detalhadas: [ADRs](adr/README.md). Evidências: [relatórios dos protótipos](../spikes/relatorios/).

---

## 1. Resultado da Fase 1

| Protótipo | Pergunta | Resultado | Números principais |
|---|---|---|---|
| **S1** | A biblioteca, com chamadas, funciona no Windows/MSVC? | ✅ Viável | Compila sem avisos; **7 834 testes aprovados**, 10 falhas analisadas (5 do ambiente ou do teste; 3 diferenças reais do Windows, reportadas em [#2111](https://github.com/oxidezap/whatsapp-rust/issues/2111)) |
| **S2** | Mensagens com conta real | ⏸ Adiado para a campanha final (ADR 0009) | Ferramenta pronta e compilada |
| **S3** | Chamadas: áudio e cancelamento de eco | ✅ Viável sem conta · ⏸ chamada real adiada | Loopback de áudio sem erros (0,9 % de um núcleo); AEC do Windows escolhido após comparar 3 candidatos, com eco simulado e real |
| **S4** | Banco cifrado no store da biblioteca | ✅ Viável | SQLCipher 4.20 + DPAPI; reabertura em 12,6 ms; escrita +22 %; nenhum texto em claro no disco |
| **S5** | Orçamento de RAM e bandeja | ✅ Viável | Janela ~73 MB (7 processos); **bandeja 5,1 MB**; abertura 0,8–1,05 s |
| **S6** | Notificações acionáveis sem janela | ✅ Viável | Resposta inline e "Atender" recebidos por um processo sem janela |
| **L1** | Licença da criptografia | ✅ Resolvida (ADR 0012) | Releases ≤ 0.7.0 contêm AGPL; o commit fixado não contém. A distribuição pública sai sob a AGPL-3.0, com o código-fonte completo, o que cumpre a licença mesmo que ela se aplique à reescrita |

**Portão de decisão:** todos os protótipos que não dependem de conta real foram aprovados. Os que dependem
(S2, S3c) passam a ser riscos aceitos, validados na campanha final, por decisão sua (ADR 0009).

## 2. O que mudou em relação à análise

1. **Cancelamento de eco:** a análise previa WebRTC APM em Rust. O `sonora` (o port em Rust) **abafa a voz local em 13 dB** na fala simultânea.
   O escolhido é o **Voice Capture DSP do Windows**, com **estimador de atraso próprio** (ADR 0005).
2. **Atraso de áudio:** o atraso informado pelo WASAPI erra 9–42 ms e varia entre execuções. O app mede o atraso por correlação.
3. **Codec de voz:** o MLow tem diferenças numéricas no Windows. O Ponte prefere Opus em 1:1 até validar o MLow (ADR 0006).
4. **Dependência fixada por commit**, nunca por release, por causa do AGPL (ADR 0001, ADR 0007).
5. **Ambiente de build:** caminho só ASCII, Strawberry Perl, CMake, cache do OpenSSL e um build por vez (ADR 0008).
6. **Banco cifrado:** a chave é validada antes de criar o pool (evita a espera de 25 s com chave errada), e os logs do SQLCipher ficam silenciados (ADR 0003).
7. **Notificações:** WinRT direto com AUMID por registro, sem MSIX. O ativador COM entra na Fase 7 (ADR 0004).
8. **Validação com conta real:** passa para o final (ADR 0009), com motor simulado durante o desenvolvimento.

## 3. Arquitetura

```
┌──────────────────────────── Processo principal (Rust, Tokio) ────────────────────────────┐
│                                                                                           │
│  ipc (Tauri + specta) ◀── comandos / eventos agrupados ──▶ services (casos de uso)       │
│        │ media://                                                │                        │
│  ┌─────▼─────┐ ┌──────────┐ ┌──────────┐ ┌──────────────────────▼───────────────────┐    │
│  │ media     │ │ notify   │ │ sync     │ │ voip                                      │    │
│  │ cache, MF │ │ WinRT    │ │ eventos →│ │ cpal/WASAPI ─▶ estimador de atraso ─▶     │    │
│  │ miniaturas│ │ AUMID,COM│ │ estado   │ │ Windows Voice Capture DSP (AEC) ─▶ 16 kHz │    │
│  └─────┬─────┘ └──────────┘ └────┬─────┘ │ ─▶ AudioSource/AudioSink · vídeo MF H.264 │    │
│        │                          │       └──────────────────────┬───────────────────┘    │
│  ┌─────▼──────────────────────────▼──────────────────────────────▼─────┐  ┌────────────┐ │
│  │ wa-adapter — trait WaEngine                                          │  │ store      │ │
│  │   ├─ WhatsAppRustEngine (produção)                                   │  │ app.db     │ │
│  │   └─ SimulatedEngine (testes, eventos gravados)                      │  │ SQLCipher  │ │
│  └───────────────────────────────┬──────────────────────────────────────┘  └────────────┘ │
│  whatsapp-rust @113f86af (voip) ─▶ protocol.db (SQLCipher, chave DPAPI)                   │
│  security: DPAPI · validação de chave · cifra de mídia · bloqueio (Windows Hello)         │
└───────────────────────────────────────────────────────────────────────────────────────────┘
   WebView2 (React) — UI pura, destruída na bandeja · Janela de chamada — criada sob demanda
```

Os princípios da análise (§5.2) continuam valendo: a UI é só projeção, o WebView não tem rede, há camada anti-corrupção,
a durabilidade vem antes do ACK, a outbox é persistente e os eventos são agrupados.

## 4. Estrutura de crates (ajustes sobre a análise §6)

- `crates/wa-adapter`: o trait `WaEngine` e a implementação de produção.
- **Novo:** `crates/wa-engine-sim`: motor simulado para testes (reproduz eventos gravados e respostas configuráveis).
- `crates/voip`: subdividido em `audio/` (cpal, reamostragem, **estimador de atraso**, **AEC do Windows**), `video/` (MF H.264) e `screen/` (WGC).
- `crates/security`: inclui validação da chave e silenciamento dos logs do SQLCipher.
- `tools/measure-tree.ps1` e `tools/summarize.py`: já existem (vindos do S5) e passam a integrar o CI.
- `tools/dev-env.ps1`: **novo**, prepara PATH, CMake, Perl e o diretório de saída ASCII.

## 5. Metas de desempenho (revisadas com dados do S5)

| Métrica | Meta da análise | Medido na Fase 1 | Meta revisada |
|---|---|---|---|
| RAM na bandeja | ≤ 60 MB | 5,1 MB (sem o motor conectado) | ≤ 40 MB **com o motor conectado** |
| RAM com a janela aberta, conectado | ≤ 180 MB | 73 MB (UI mínima, sem motor) | ≤ 180 MB (mantida: a UI real vai crescer) |
| Inicialização a frio | ≤ 1,5 s | 0,77–1,05 s | ≤ 1,5 s (mantida) |
| Reabrir da bandeja | — | ~0,8 s | ≤ 1,0 s |
| CPU do áudio em chamada | — | 0,9 % de um núcleo (loopback Opus) + 0,4 % (AEC) | ≤ 3 % de um núcleo em voz |

## 6. Roadmap revisado

As fases 2 a 13 seguem a análise (§8), com três mudanças:
- **Fase 2** inclui o `wa-engine-sim`, o CI Windows com a suíte da biblioteca e o cache do OpenSSL.
- **Fase 10 (chamadas)** inclui o estimador de atraso e o AEC do Windows. Todo o áudio é testado localmente (loopback e testes acústicos), sem conta.
- **Novas fases finais**, depois do instalador:

| Fase | Conteúdo |
|---|---|
| 14 — Empacotamento e atualização | Instalador assinado, bootstrap do WebView2, updater (como na análise) |
| **15 — Campanha de homologação** | Um número dedicado vinculado ao app, com a conta pessoal só como contato do outro lado (decisão de 26/11/2026, `docs/roteiro-homologacao.md`); roteiro do S2; chamada real (S3c, incluindo MLow); 29 verificações da matriz; validação de cada linha da matriz |
| **16 — Estabilização** | Correção do que a campanha encontrar; nova rodada de medições; release pessoal |

## 7. Riscos atualizados

| Risco | Prob. | Impacto | Situação / mitigação |
|---|---|---|---|
| Interoperabilidade real (mensagens, sync) só testada no final | Média | Alto | Motor simulado, fixtures reais da lib e fase 16 reservada |
| MLow no Windows | Média | Alto | Opus em 1:1; #2111 upstream; patch local com `libm` |
| `signal_flush` no Windows | Média | Médio | Investigar com o mantenedor antes da Fase 4 |
| Estimador de atraso com Bluetooth (150–250 ms) | Média | Médio | Teste acústico com caixa/fone Bluetooth na Fase 10 |
| API do Voice Capture DSP (antiga) | Baixa | Médio | Alternativa documentada (WebRTC C++); avaliar AEC por APO no Windows 11 |
| Mudança de protocolo / API da lib | Alta | Médio/Alto | Commit fixado, `wa-adapter`, suíte no CI |
| Licença (reescrita não clean-room) | — | Alto para distribuição pública | Parecer jurídico ou AGPL antes de distribuir |
| Build pesado (OpenSSL ~30 min) | Alta | Baixo | Cache no CI; vcpkg como alternativa |

## 8. Pendências da Fase 1

1. **29 verificações manuais da matriz.** Pela decisão atual, ficam para a Fase 15.
   Elas só observam o **app oficial** e não usam o Ponte. Por isso dá para fazê-las antes com qualquer conta no app oficial, se você quiser.
   Fazer antes evita construir telas que talvez o oficial nem tenha.
2. **Variante do S5 com WebView oculto:** opcional; pode entrar na Fase 7.
3. **AEC por APO do Windows 11:** depende de uma máquina com Windows 11.

## 9. Decisões para aprovação

1. Aceitar os **ADRs 0001–0009** como estão, ou indicar ajustes.
2. Aprovar o **roadmap revisado** (fases 15 e 16, homologação só no final).
3. Escolher quando fazer as **29 verificações do app oficial**: agora (com qualquer conta, no app oficial) ou na Fase 15.
4. **Repositório e CI:** criar um repositório **privado** no seu GitHub para o código do Ponte, com CI Windows.
   Criar repositório é uma ação na sua conta e só é feita com sua autorização.
5. Autorizar o **início da Fase 2 (Fundação)**.
