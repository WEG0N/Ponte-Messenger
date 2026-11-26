# Fase 11b — Bloqueio do app e configurações: relatório

**Data:** 26/11/2026 · **Situação:** implementado e testado. Duas coisas ficam para a Fase 15, com o usuário presente:
o Windows Hello real (que abre um pedido do Windows) e conferir o "abrir com o Windows" depois de reiniciar o
computador.

## O que funciona

### Bloqueio do app (K09)

- **Modos.** Desligado, Windows Hello (rosto, digital ou PIN do Windows) ou senha local.
- **A senha.**
  - **Como fica guardada:** só como hash Argon2id (19 MiB, 2 passagens, sal aleatório) em `app-lock.json`, nunca o
    texto.
  - **Tentativas:** depois de 5 erros, espera crescente (30 s, 60 s… até 15 min).
  - **Mudanças:** trocar a senha ou sair do modo senha pede a senha atual.
- **Windows Hello.**
  - **Na frente do app:** o pedido abre sobre a janela, pela interface de interop do Windows feita para apps de
    desktop.
  - **Opção:** só aparece se o Hello está configurado neste computador.
  - **Com senha:** o Hello também serve como alternativa.
- **Quando trava.**
  - Ao abrir o app.
  - Ao fechar a janela para a bandeja.
  - Depois de 1, 5, 15 ou 60 minutos sem uso.
  - Em "Bloquear agora".
- **Enquanto travado.**
  - A interface não monta nada do app, só a tela de desbloqueio.
  - A mídia não é servida (o protocolo `media://` responde "bloqueado").
  - Os avisos do Windows não mostram o texto das mensagens.
- **Não consigo desbloquear.**
  - **O que faz:** "Desconectar e apagar" desvincula (se houver conexão), apaga os dados da conta deste computador e
    tira o bloqueio.
  - **A conta:** continua no celular.
  - **Arquivo de bloqueio estragado:** o app continua bloqueado; nunca vira "sem bloqueio".

### Configurações deste computador

Ficam em `preferences.json`, fora do banco da conta, e valem na hora.

| Ajuste | O que faz |
|---|---|
| Notificações (L02) | Avisos de conversas, de grupos e de chamadas (a janela da chamada aparece de qualquer jeito); mostrar o texto; som |
| Conversas (L04) | Enter envia (ou Ctrl+Enter, com Enter quebrando a linha); corretor ortográfico |
| Aparência (L03) | Tamanho da interface: 80 %, 90 %, 100 %, 110 %, 125 % e 150 % |
| Inicialização (L10) | Abrir com o Windows (pela chave `Run` do usuário, sem administrador); abrir só na bandeja |

### Armazenamento (L05)

- **Quanto ocupa.** A mídia baixada é medida nos próprios arquivos do disco, por tipo e pelas 30 conversas que mais
  ocupam.
- **Liberar.** Por tipo, por conversa ou tudo, com confirmação.
  - **O que sai:** só o que pode ser baixado de novo; as mensagens ficam.
  - **O que fica:** a mídia ainda não enviada, e a tela diz quanto ela ocupa.

### Sobre (L11)

- **O app.** Versão e o aviso de cliente independente, não oficial.
- **Licenças de terceiros.**
  - **Quais:** 431 componentes Rust e 5 da interface, mais o modelo de fala, com busca.
  - **De onde vêm:** do `cargo metadata` (sem rede) e do `node_modules`, gerados por `tools/licenses.py`.
  - **Teste:** falha se entrar alguma dependência só com licença copyleft (GPL, AGPL, LGPL e afins), para revisar antes
    de distribuir.
  - **A cadeia criptográfica:** a lista mostra `wacore-libsignal` declarado como MIT AND BSD-3-Clause. A questão da
    licença dessa cadeia, levantada antes de qualquer distribuição pública, continua aberta: a declaração do pacote não
    a resolve sozinha.

## Downloads desta etapa (autorizados)

Quatro pacotes Rust do RustCrypto, para o hash da senha, todos com licença MIT OR Apache-2.0:

- `argon2` 0.5.3;
- `password-hash` 0.5.0;
- `blake2` 0.10.6;
- `base64ct` 1.8.3.

## Testes desta etapa

- **Rust:**
  - **Senha:** hash e verificação, com sal diferente a cada vez, senha curta ou longa recusada e acentos aceitos.
  - **Tentativas:** espera depois de 5 erros, crescente até o teto.
  - **Arquivo de bloqueio:** a senha não vai para o disco; arquivo estragado ou senha sem hash continuam bloqueados.
  - **Preferências:** salvar, carregar, campo faltando, zoom fora da faixa, arquivo ilegível; regras de aviso e prévia.
  - **Iniciar com o Windows:** gravar e apagar o valor numa chave de teste própria, criada e apagada no teste.
  - **Aviso sem som:** `<audio silent>`.
  - **Armazenamento:** listar a mídia baixada, liberar por conversa e tipo, mídia pendente intocada, fotos de perfil
    vencidas; ordenação por tamanho.
- **Interface (vitest):**
  - Enter e Ctrl+Enter;
  - tempo sem uso;
  - opções iguais às do núcleo;
  - licenças completas, sem copyleft, com busca e endereços seguros;
  - nomes dos tipos de mídia.
- **Pipeline completo.**

## Pendências

- **L08 (atalhos globais e lista consultável):** Fase 12, junto com a acessibilidade por teclado.
- **L07 (idioma):** Fase 12.
- **Não feitos:**
  - L02: reações e status como tipos de aviso próprios;
  - L03: papel de parede;
  - L04: substituição de emoji;
  - L05: download automático;
  - L09: teste de microfone e câmera.
- **K09:** o bloqueio trava a interface, a mídia e os avisos. Os comandos do núcleo não são barrados um a um.
