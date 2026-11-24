# L1 — Licença da cadeia criptográfica (whatsapp-rust / wacore-libsignal)

**Resultado: ⚠️ RESOLVIDO TECNICAMENTE NO CÓDIGO ATUAL · PENDENTE DE REVISÃO JURÍDICA para distribuição pública** · 23/11/2026

## Pergunta

O whatsapp-rust se declara MIT. A implementação do protocolo Signal que ele usa (`wacore/libsignal`) é derivada do
libsignal da Signal Messenger, que é **AGPL-3.0**? Se for, qualquer distribuição do Ponte teria de ser AGPL.

## Método

Análise do histórico git do repositório `oxidezap/whatsapp-rust` (clone em `vendor/whatsapp-rust`, HEAD
`113f86afb51e4fea60750cef9bdb2dc24890b27d`, 23/11/2026): busca por cabeçalhos SPDX, avisos de copyright e commits relevantes.

## Achados

| Fato | Evidência |
|---|---|
| Em **15/08/2025**, o projeto incorporou ("vendorizou") o código do libsignal da Signal | commit `6a3bcb00` "feat: vendoring libsignal", com arquivos que trazem `Copyright 2020-2021 Signal Messenger, LLC.` e `SPDX-License-Identifier: AGPL-3.0-only` |
| Esse código continuou presente, com cabeçalho AGPL, em todas as versões publicadas | 31 arquivos `.rs` com cabeçalho AGPL na tag **v0.7.0** (ago/2026), a release mais recente |
| Ao mesmo tempo, o crate declarava `license = "MIT"` | `Cargo.toml` do workspace. **A declaração MIT não correspondia ao conteúdo** |
| Em **05/11/2026**, o mantenedor substituiu o código herdado | commit `1017f263` "feat(signal): replace inherited Signal code with a storage-compatible sans-I/O engine (#1842)": 146 arquivos, +21 601 / −25 696 linhas |
| Depois desse commit não resta cabeçalho AGPL nem menção a "Signal Messenger" | `git grep` em `1017f263` e em HEAD: 0 ocorrências |
| O crate agora declara `MIT AND BSD-3-Clause` | O trecho BSD-3 vem de partes da `curve25519-dalek` 5.0.0 (aritmética de curva), com licença retida em `wacore/libsignal/src/curve/LICENSE`. BSD-3 é permissiva |
| **Nenhuma release publicada contém a substituição** | `1017f263` não está em nenhuma tag de versão. Só HEAD/main tem o código novo |

### Demais dependências (árvore do workspace, 600+ pacotes)

Quase tudo é permissivo (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0). As exceções:
- `colored` (MPL-2.0): usado só por ferramentas internas da lib, **fora** da árvore de runtime do `whatsapp-rust` com `voip`.
- `r-efi` (MIT OR Apache-2.0 OR LGPL-2.1+): escolhemos MIT.
- libopus (via `opusic-sys`): BSD-3. SQLite: domínio público. SQLCipher (S4): BSD-3. OpenSSL 3 (S4): Apache-2.0.

## Interpretação técnica (não é parecer jurídico)

1. **v0.7.0 e anteriores:** contêm código AGPL-3.0. Distribuir um app com essas versões obrigaria a cumprir a AGPL
   (código-fonte completo do app sob AGPL). **Decisão: o Ponte nunca usa v0.7.0 nem versões anteriores.**
2. **HEAD ≥ `1017f263`:** não há mais código com cabeçalho AGPL. Mas a reescrita foi feita **pelo mesmo autor que tinha o
   código AGPL diante de si**, com objetivo declarado de compatibilidade de armazenamento. **Não é uma reescrita "clean-room".**
   Se ela é juridicamente uma obra independente ou derivada é uma questão para advogado.
3. **Uso pessoal e privado (decisão atual):** a AGPL só impõe obrigações a quem distribui o software ou o oferece por rede.
   O uso pessoal não é afetado em nenhum dos cenários.

## Decisões e recomendações

- **Fixar a dependência em commit ≥ `1017f263`** (hoje `113f86af`) e registrar o hash no ADR do motor.
- Adicionar `cargo-deny` no CI com política de licenças permissivas (a própria lib já usa uma) e uma verificação que
  **falha o build** se aparecer `AGPL`, `GPL` ou `Signal Messenger` em qualquer fonte de dependência.
- **Antes de qualquer distribuição pública**, uma de três saídas:
  - (a) parecer jurídico aceitando a reescrita como independente; ou
  - (b) licenciar o próprio Ponte como **AGPL-3.0** (compatível em qualquer cenário; exige publicar o código-fonte do Ponte); ou
  - (c) contratar uma auditoria de proveniência do código (comparação estrutural do `wacore-libsignal` atual com o libsignal original).
  A opção (b) elimina o risco por completo e é coerente com um cliente não oficial, que dificilmente seria comercializado.
- **Comunicação ao mantenedor (autorizada em 23/11/2026).** Já existia a issue
  [#1828](https://github.com/oxidezap/whatsapp-rust/issues/1828), aberta por terceiros, com o mesmo diagnóstico.
  Ela foi fechada pelo PR #1842, que fez a substituição. Para não duplicar, deixei
  [um comentário nela](https://github.com/oxidezap/whatsapp-rust/issues/1828#issuecomment-7117442483) sobre o que ficou em aberto:
  as versões 0.3.0–0.7.0 do `wacore-libsignal` continuam no crates.io como `MIT`, sem yank, e nenhuma release contém a correção ainda.
  Sugeri avisar nas notas da próxima versão e, a critério do mantenedor, fazer yank ou anotar as versões antigas.
- O PR #1842 descreve a mudança como substituição do "inherited Signal code" por um motor novo e diz que o formato
  de armazenamento das sessões continua compatível. Isso **reforça** que não é uma reescrita clean-room: o parecer jurídico continua necessário
  antes de qualquer distribuição pública.

## Conclusão

A questão está **tecnicamente resolvida para o uso pessoal** e **mitigada no código atual**, mas **não está encerrada para
distribuição pública**: isso continua dependendo da revisão jurídica, como você já tinha condicionado.
