# ADR 0011 — Medidas para reduzir o risco de restrição da conta

**Situação:** Aceito (25/11/2026, pedido do usuário)

## Contexto

Os termos do WhatsApp não permitem clientes de terceiros, e o WhatsApp pode restringir ou banir contas que os usam.
O risco não pode ser eliminado, mas os sinais mais associados a restrições são conhecidos:

- comportamento de robô ou spam (muitas conversas novas, mensagens a desconhecidos, denúncias);
- varredura de números ("tem WhatsApp?" em sequência);
- cliente desatualizado ou com comportamento anormal (protocolo antigo, reconexão em loop, pedidos em massa);
- conta nova com pouco uso fazendo muita coisa de uma vez.

## Decisão

1. **Modo dispositivo conectado.** O Ponte Messenger se vincula como dispositivo conectado (como o WhatsApp Web) e nunca
   registra a conta como aparelho principal.
2. **Limites de ritmo no núcleo** (`apps/desktop/src-tauri/src/limits.rs`), para que nenhuma tela dispare excesso:
   - "este número tem WhatsApp?": até 10 por minuto e 60 por dia;
   - fotos de perfil buscadas no servidor: até 30 por minuto, no máximo 3 ao mesmo tempo, com cache de 24 h e só
     quando aparecem na tela;
   - conversas novas: até 20 por hora;
   - encaminhamento: até 5 conversas de uma vez, como no app oficial (a aplicar quando o encaminhamento, C05, for implementado).
3. **Comportamento de pessoa:**
   - presença "online" só com a janela em uso; "indisponível" ao sair dela (após 3 s) ou ao fechar para a bandeja;
   - confirmação de leitura só com a conversa aberta e a janela em foco;
   - "digitando" com intervalo;
   - mídia baixada sob demanda.
4. **Sem automação.** O app não terá envio em massa, robôs, respostas automáticas nem listas de transmissão para
   desconhecidos.
5. **Respeito às respostas do servidor.** "Conta restrita", "versão recusada" e "sessão aberta em outro lugar"
   interrompem as tentativas. A reconexão usa espera crescente (da biblioteca).
6. **Biblioteca sempre atualizada.** Versão de protocolo antiga é um dos sinais mais fortes. Rotina a partir da Fase 13:
   - a cada atualização do whatsapp-rust, ler as mudanças;
   - atualizar o commit fixado em `vendor/` com `tools/fetch-vendor.ps1`, que confere o commit e procura código AGPL;
   - rodar a suíte inteira e publicar uma versão nova pela atualização automática (GitHub Releases, Fase 14).
   - Se o servidor recusar a versão (`ClientOutdated`), o app avisa e não insiste.
7. **Aviso ao usuário** na primeira abertura, que exige "Entendi" para continuar: o app é não oficial, existe risco
   de restrição, e não convém usá-lo com uma conta essencial para o trabalho.

## Guia para a campanha com números reais (Fase 15)

- Usar os dois números de teste por alguns dias antes, no celular, com conversas normais com contatos reais.
- Não testar envio em massa nem verificação de muitos números. Os roteiros usam poucas conversas, com contatos que
  se conhecem.
- Espaçar os testes de vínculo e desvínculo (não vincular e desvincular dezenas de vezes no mesmo dia).
- Se aparecer "conta restrita", parar os testes com aquele número e registrar o que estava sendo feito.

## Consequências

- Algumas ações podem mostrar "muitas em pouco tempo, tente de novo em N s". É intencional.
- As medidas reduzem o risco, mas não o eliminam. A decisão de distribuir continua dependendo da avaliação dos
  termos de uso (ADR 0010).
