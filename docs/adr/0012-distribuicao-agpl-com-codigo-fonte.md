# ADR 0012 — Distribuição pública: programa sob a AGPL-3.0, com o código-fonte completo

**Situação:** Aceito (26/11/2026, decisão do usuário) · **Resolve:** o item 5 do ADR 0007 e a condição do ADR 0010 ·
**Evidência:** [L1](../../spikes/relatorios/L1-licenca-cadeia-criptografica.md)

## Contexto

A cadeia criptográfica do whatsapp-rust (`wacore-libsignal`) foi reescrita a partir do libsignal da Signal, que é
AGPL-3.0. A reescrita não foi feita de forma independente ("clean-room"). Se ela for considerada obra derivada, o
programa distribuído, isto é, o executável com todas as dependências, precisa cumprir a AGPL-3.0.

O ADR 0007 deixou três saídas para a distribuição pública:

- (a) parecer jurídico;
- (b) distribuir sob a AGPL-3.0;
- (c) auditoria de proveniência.

## Decisão

Saída **(b)**: toda versão distribuída do Ponte Messenger é oferecida nos termos da **AGPL-3.0**, com o código-fonte
completo correspondente. Assim a distribuição cumpre a licença **mesmo que** a AGPL se aplique à cadeia criptográfica.

- **O código do Ponte continua MIT** (`LICENSE`, ADR 0010). A MIT é compatível com a AGPL: quem quiser reaproveitar só
  o código do Ponte, sem o whatsapp-rust, continua podendo usá-lo sob a MIT.
- **O que vale para o programa inteiro:** a AGPL-3.0 (`LICENSES/AGPL-3.0.txt`). O `NOTICE` explica a combinação.
- **As dependências** mantêm as próprias licenças. Todas são permissivas e compatíveis com a AGPL-3.0: MIT, Apache-2.0,
  BSD, ISC, Zlib, MPL-2.0, Unicode-3.0 e CDLA-Permissive-2.0. O teste da tela "Sobre" falha se entrar dependência só
  com licença copyleft, para revisar antes.

## O que cada versão publicada precisa ter

1. **O código-fonte correspondente**, no mesmo lugar do instalador e pelo mesmo tempo.
   - É o pacote gerado por `tools/source-bundle.ps1`: o repositório na versão, mais o whatsapp-rust no commit fixado
     (que fica fora do git, em `vendor/`) e as instruções de compilação.
   - O pacote traz o hash de cada parte, para conferir.
2. **Os avisos:** `NOTICE`, `LICENSE` (MIT) e `LICENSES/AGPL-3.0.txt`, no pacote de fontes e no instalador.
3. **Na tela "Sobre":** o aviso de que o programa é distribuído sob a AGPL-3.0 e o link para o código-fonte. O endereço
   é definido na compilação da versão (`VITE_SOURCE_URL`); sem ele, a tela diz que o código acompanha o instalador.
4. **Nenhuma restrição extra.**
   - Nada de termos de uso que proíbam modificar, estudar ou redistribuir.
   - A assinatura de código e o atualizador automático são permitidos, desde que o código-fonte continue disponível.
     O atualizador não é "proteção técnica" contra modificação.

## Consequências

- (+) A distribuição pública deixa de depender de parecer jurídico quanto à licença.
- (+) Coerente com distribuir de graça.
- (−) **Publicar o código aumenta a visibilidade do projeto.** O risco de restrição pela Meta (ADR 0011) e a avaliação
  dos termos de uso do WhatsApp continuam valendo e não mudam com a licença.
- (−) **Prazo do código-fonte:** cada versão precisa manter o próprio código disponível enquanto o instalador dela
  estiver disponível.
- **Publicar o repositório (hoje privado)** é uma ação separada, decidida pelo usuário no momento da primeira versão
  pública. Nada é publicado por este ADR.
- **Seção 13 da AGPL (uso pela rede):** não se aplica. O Ponte é um aplicativo local, não um serviço oferecido a
  outros pela rede.
