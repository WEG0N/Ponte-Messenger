# Fase 11a — Privacidade, contatos bloqueados e perfil: relatório

**Data:** 26/11/2026 · **Situação:** implementado e conferido com o motor simulado. A validação com o celular real
fica para a Fase 15 (ADR 0009): conferir que cada mudança aparece no app oficial.

## O que funciona

### Privacidade (Configurações → Privacidade)

Os valores vêm do servidor ao abrir a tela e voltam para ele a cada mudança. Por isso a tela precisa de conexão; sem
ela, mostra o erro e "Tentar de novo".

| Ajuste | Opções |
|---|---|
| Visto por último (K01) | Todos, Meus contatos, Ninguém |
| Online (K01) | Todos, Igual ao visto por último |
| Foto do perfil (K02) | Todos, Meus contatos, Ninguém |
| Recado (K03) | Todos, Meus contatos, Ninguém |
| Confirmação de leitura (K04) | Todos (ligada), Ninguém (desligada) |
| Quem pode me adicionar a grupos (K05) | Todos, Meus contatos, Ninguém |
| Quem pode me ligar (J14) | Todos, Só conhecidos (silencia desconhecidos) |

- **"Meus contatos, exceto…".** Quando vem do celular, aparece como está, com o aviso de que a lista de exceções é
  editada lá. Daqui não se monta essa lista: seria preciso o controle de versão da lista do servidor, que fica para
  depois.
- **Combinações inválidas.** O núcleo recusa antes de ir à rede (teste).
- **Temporizador padrão (K07).**
  - **Opções:** desligado, 24 horas, 7 dias e 90 dias, para novas conversas.
  - **De outro aparelho:** uma mudança feita no celular chega pelo aviso do servidor e fica guardada no banco local.
- **Desativar prévias de link (K08).**
  - **Onde vale:** na conta toda, sincronizado entre aparelhos pelo app-state. Uma mudança no celular também chega.
  - **Efeito aqui:** o app ainda não gera prévias (C19), então ainda não há requisição a evitar.
  - **"Proteger IP em chamadas":** a biblioteca não expõe.
- **Só no celular (K10).** A tela avisa que verificação em duas etapas, mudar de número e apagar a conta são feitos no
  celular. Não há botão falso.

### Contatos bloqueados (K06, E05)

- **Lista.** Vem do servidor, com os nomes, e cada contato tem "Desbloquear".
- **Bloquear.** Pela lista de contatos ("Bloquear contato") ou pelo menu da conversa 1:1 ("Bloquear contato", com
  confirmação).

### Perfil (Configurações → Perfil, L01 e L06)

- **Foto.**
  - **Trocar:** a imagem escolhida é recortada no quadrado central e enviada em 640×640 como JPEG. A qualidade baixa
    até caber em 1 MB.
  - **Remover:** tira a foto.
  - **Depois da troca:** a foto guardada desta conta é marcada como vencida, para aparecer a nova.
- **Nome.** Até 25 caracteres, como no app oficial, contando emojis por caractere; o contador mostra quanto ainda cabe.
- **Recado.** Até 139 caracteres; salvar vazio apaga. Vai pela mesma requisição que o WhatsApp Web usa, para o
  celular mostrar a mudança.
- **Aparelhos conectados (L06).** Mostra quantos são, contando o celular, e orienta a gerenciar no celular.

### Já existentes, agora registrados na matriz

- **K11:** o banco é cifrado (SQLCipher com chave protegida por DPAPI) e a mídia também é cifrada em disco.
- **K12:** os logs passam por redação obrigatória.

## Por dentro

- **Domínio.** Novo `ponte_core_domain::privacy`:
  - chaves e escolhas;
  - o que cada chave aceita, alinhado com o que o servidor aceita (teste);
  - os temporizadores válidos.
- **Motor.**
  - **Privacidade:** `privacy`/`set_privacy` sobre `fetch_privacy_settings`/`set_privacy_setting`, com o mapeamento
    para as categorias do servidor.
  - **Bloqueio:** `blocked`/`set_blocked`, com os números resolvidos de LID para telefone.
  - **Conta:** `set_default_timer`, `set_link_previews_off`, e o perfil em `own_profile` (usync), `set_profile_name`,
    `set_about` e `set_profile_photo`.
  - **Evento novo:** `AccountSetting`, vindo de `DisableLinkPreviewsUpdate` e de `DisappearingModeChanged` desta conta.
- **Banco.** O temporizador e as prévias ficam na tabela `meta`, com o prefixo `conta.`, e somem com a conta.
- **Limites do perfil** (nome, recado, foto JPEG de até 1 MB) conferidos no núcleo antes de mandar.

## Testes desta etapa

- **Rust:**
  - **Domínio:** escolhas por chave, exceções não editáveis aqui, temporizadores.
  - **Banco:** guardar, trocar e ler preferências sem misturar com as outras chaves.
  - **Motor simulado:** `privacy_blocking_and_account_settings`.
    - Sem conexão, falha.
    - Mudar e ler a privacidade; combinações inválidas recusadas.
    - Bloquear e desbloquear.
    - Temporizador inválido recusado, e o válido chega como evento.
    - Limites de nome e recado, recado vazio apaga, foto que não é JPEG recusada.
- **Interface (vitest):**
  - textos e temporizadores iguais aos do núcleo;
  - recorte quadrado (paisagem, retrato, zoom);
  - contagem de caracteres com emoji.
- **Pipeline completo.**

## Pendências

- **K01–K05:** montar a lista de exceções ("Meus contatos, exceto…") daqui.
- **K09:** bloqueio do app (Windows Hello ou senha), na Fase 11b.
- **L02–L05, L07–L11:** as demais configurações, na Fase 11b.
