# Fase 15: resultados da homologação

Uma linha por item da matriz. **Resultado:** ok, falha, parcial ou n/t (não testado, com o motivo). Preencher com a
data. Montagem e cuidados em `docs/roteiro-homologacao.md`; falhas viram tarefas da Fase 16.

| Item | Nome | Antes | Resultado | Data | Observação |
|---|---|---|---|---|---|
| A01 | Vincular por QR code | 🟨 | ok | 01/12/2026 | QR com o instalador da 0.1.0; conectou e sincronizou o histórico. A 1ª instalação foi feita pelas ferramentas do Claude e caiu na área redirecionada do pacote MSIX dele; refeita pelo usuário |
| A02 | Vincular por número de telefone (código) | 🟨 |  |  |  |
| A03 | Sessão persistente | 🟨 | ok | 01/12/2026 | saiu pela bandeja e reabriu: conectou em 0,7 s com a sessão guardada, sem QR |
| A04 | Reconexão inteligente | 🟨 | ok | 01/12/2026 | internet cortada: Desconectado e de volta sozinho em ~13 s |
| A05 | Desvinculação remota | 🟨 |  |  |  |
| A06 | Sessão substituída / conflito | 🟨 |  |  |  |
| A07 | Cliente desatualizado / restrição de conta | 🟨 |  |  |  |
| A08 | Sincronização inicial e offline | 🟨 | ok | 01/12/2026 | histórico inicial chegou (blocos RECENT e bootstrap); aviso de app state incompleto no começo |
| A09 | Vinculação por passkey | ⬜ |  |  |  |
| A10 | Várias contas no mesmo app | 🟨 | ok | 01/12/2026 | conta pessoal adicionada por "Adicionar conta" (escolha do usuário); alterna entre as duas pelas configurações sem perder a sessão |
| B01 | Lista de conversas | 🟨 | falha → corrigido | 01/12/2026 | apareciam conversas vazias (cascas do histórico: contatos da agenda, uma farmácia aberta sem mensagens no celular de teste); o celular esconde. Corrigido: a lista só mostra conversas com mensagem, grupos, fixadas, favoritas, com rascunho ou limpas. Conferido na 2ª instalação: ok |
| B02 | Fixar conversa | 🟨 | ok | 01/12/2026 | fixar e desafixar sincronizam nos dois sentidos |
| B03 | Arquivar | 🟨 | ok | 01/12/2026 | arquivar no Ponte e desarquivar no celular sincronizam |
| B04 | Silenciar conversa | 🟨 | ok | 01/12/2026 | silenciar 8 h sincroniza e suprime o aviso do Windows |
| B05 | Marcar como lida/não lida | 🟨 | ok | 01/12/2026 | abrir a conversa zera a contagem e P vê os tiques azuis |
| B06 | Apagar / limpar conversa | 🟨 | ok | 01/12/2026 | limpar some as mensagens no celular e a conversa fica na lista |
| B07 | Filtros | 🟨 |  |  |  |
| B08 | Listas personalizadas | 🟨 |  |  |  |
| B09 | Favoritos | 🟨 |  |  |  |
| B10 | Conversas trancadas | 🟨 |  |  |  |
| B11 | Rascunhos | 🟨 |  |  |  |
| B12 | Mensagem para si mesmo | 🟨 |  |  |  |
| B13 | Nova conversa | 🟨 |  |  |  |
| C01 | Enviar/receber texto | 🟨 | ok | 01/12/2026 | receber de P na hora; enviar respondendo pelo aviso do Windows chegou em P |
| C02 | Formatação de texto | 🟨 | ok | 01/12/2026 | emojis, parágrafos, negrito e itálico iguais ao celular |
| C03 | Responder (citar) | ✅ | ok | 01/12/2026 | resposta citando mensagem antiga: trecho aparece e leva à original |
| C04 | Responder em privado | ✅ |  |  |  |
| C05 | Encaminhar | 🟨 | ok | 01/12/2026 | encaminhada chega em P com o rótulo |
| C06 | Editar mensagem | 🟨 | ok | 01/12/2026 | edição dentro do prazo: P vê o texto novo com "Editada" |
| C07 | Apagar para mim | 🟨 |  |  |  |
| C08 | Apagar para todos | 🟨 | ok | 01/12/2026 | apagar para todos: P vê "Mensagem apagada" |
| C09 | Reações | 🟨 | ok | 01/12/2026 | reação do Ponte aparece em P |
| C10 | Menções | 🟨 | ok | 01/12/2026 | menção a T no grupo: aviso e destaque |
| C11 | Fixar mensagem | 🟨 |  |  |  |
| C12 | Mensagens favoritas | 🟨 |  |  |  |
| C13 | Recibos | 🟨 | ok | 01/12/2026 | enviado, entregue e lido nos dois sentidos |
| C14 | Digitando / gravando | 🟨 |  |  |  |
| C15 | Mensagens temporárias | 🟨 | ok | 01/12/2026 | temporárias de 24 h ligadas e desligadas: P vê o aviso |
| C16 | Visualização única | 🟨 |  |  |  |
| C17 | Enquetes | 🟨 | ok | 01/12/2026 | enquete criada no Ponte; voto de P aparece no Ponte |
| C18 | Eventos | 🟨 |  |  |  |
| C19 | Prévia de links | 🟨 | ok | 01/12/2026 | prévia de link recebido com título e imagem |
| C20 | Mensagens indecifráveis | 🟨 |  |  |  |
| C21 | Mensagens de sistema | 🟨 |  |  |  |
| C22 | Seleção múltipla | ✅ |  |  |  |
| C23 | Tradução de mensagens | 📱 |  |  |  |
| C24 | Contato (vCard) | 🟨 |  |  |  |
| C25 | Localização | 🟨 |  |  |  |
| C26 | Mensagens de empresas | 🟨 |  |  |  |
| C27 | Colar / arrastar e soltar | 🟨 | ok | 01/12/2026 | imagem colada com Ctrl+V e arquivo arrastado do Explorador chegam em P |
| C28 | Emojis | 🟨 |  |  |  |
| C29 | Busca na conversa | 🟨 |  |  |  |
| C30 | Busca global | 🟨 | ok | 01/12/2026 | palavra de mensagem antiga aparece nos resultados e leva até ela |
| C31 | Carregar histórico antigo | 🟨 |  |  |  |
| C32 | Respostas rápidas / etiquetas (Business) | 🟨 | ok | 01/12/2026 | etiquetas do celular com cor no filtro e no menu da conversa; respostas rápidas pelo "/atalho" |
| D01 | Imagens | 🟨 | ok | 01/12/2026 | foto recebida com miniatura e aberta grande; envio de foto chegou em P (prévia antes do envio: ver D13) |
| D02 | Álbuns | 🟨 |  |  |  |
| D03 | Vídeos | 🟨 | ok | 01/12/2026 | vídeo recebido toca |
| D04 | GIFs | 🟨 |  |  |  |
| D05 | Documentos | 🟨 | ok | 01/12/2026 | PDF recebido abre e "Salvar" põe cópia em Downloads |
| D06 | Gravar mensagem de voz | 🟨 | ok | 01/12/2026 | mensagem de voz gravada no Ponte, P ouve bem |
| D07 | Reproduzir voz | 🟨 | ok | 01/12/2026 | mensagem de voz recebida toca |
| D08 | Transcrição de voz | 🟨 | ok | 01/12/2026 | transcrição, segundo o usuário (bloco 5 "tudo certo") |
| D09 | Vídeo-mensagem circular | 🟨 | ok | 01/12/2026 | vídeo-mensagem circular de P aparece em círculo e toca com som |
| D10 | Figurinhas | 🟨 | ok | 01/12/2026 | figurinha recebida sem fundo |
| D11 | Criador de figurinhas | 🟨 |  |  |  |
| D12 | Visualizador de mídia | 🟨 | ok | 01/12/2026 | foto abre grande no visualizador |
| D13 | Editor antes de enviar | 🟨 | falha → corrigido | 01/12/2026 | prévia vazia e editor com "Não foi possível abrir a imagem": o protocolo media:// só servia arquivos já no banco, e o anexo preparado ainda não está (defeito desde a Fase 6b). Corrigido: o núcleo guarda na memória o tipo dos anexos preparados. Conferido na 2ª instalação: prévia e editor ok |
| D14 | Câmera do PC | 🟨 |  |  |  |
| D15 | Mídia, links e documentos | 🟨 |  |  |  |
| D16 | Download automático e armazenamento | 🟨 |  |  |  |
| E01 | Lista de contatos | 🟨 |  |  |  |
| E02 | Pesquisa de contatos | 🟨 |  |  |  |
| E03 | Fotos de perfil | 🟨 |  |  |  |
| E04 | Dados do contato | 🟨 | falha → corrigido | 01/12/2026 | na conversa individual o topo (foto e nome) estava desligado e os dados do contato não abriam. Corrigido, e a foto na lista ganhou o cartão de perfil do app oficial (mensagem, voz, vídeo, dados). Conferido na 2ª instalação: ok. Depois, clicar fora do cartão ou dar Enter num botão dele também abria a conversa por baixo; corrigido |
| E05 | Bloquear/desbloquear | 🟨 |  |  |  |
| E06 | Adicionar/editar contato pelo desktop | 🟨 |  |  |  |
| E07 | Código de segurança | 🟨 |  |  |  |
| E08 | Nomes de usuário | 🟨 |  |  |  |
| E09 | Perfil comercial | 🟨 |  |  |  |
| E10 | Denunciar | 🟨 |  |  |  |
| F01 | Criar grupo | 🟨 | ok | 01/12/2026 | grupo de teste criado no Ponte com P |
| F02 | Editar nome, descrição, foto | 🟨 | ok | 01/12/2026 | nome, foto e descrição mudados no Ponte; P vê |
| F03 | Adicionar/remover participantes | 🟨 |  |  |  |
| F04 | Administradores | 🟨 | ok | 01/12/2026 | promover e rebaixar P |
| F05 | Configurações do grupo | 🟨 |  |  |  |
| F06 | Link de convite | 🟨 | ok | 01/12/2026 | link de convite gerado |
| F07 | Pedidos de entrada | 🟨 | ok | 01/12/2026 | com aprovação ligada, o pedido de P pelo link aparece para aprovar |
| F08 | Sair / apagar grupo | 🟨 |  |  |  |
| F09 | Participantes | 🟨 |  |  |  |
| F10 | Histórico de alterações | 🟨 |  |  |  |
| F11 | Etiquetas de membro | 🟨 |  |  |  |
| G01 | Ver comunidades | 🟨 | ok | 01/12/2026 | nome da comunidade aparece na lista |
| G02 | Criar comunidade | 🟨 | ok | 01/12/2026 | comunidade criada no Ponte |
| G03 | Gerenciar grupos vinculados | 🟨 | ok | 01/12/2026 | grupo de teste vinculado à comunidade |
| G04 | Avisos da comunidade | 🟨 |  |  |  |
| G05 | Entrar em grupos da comunidade | 🟨 |  |  |  |
| G06 | Sair / desativar comunidade | 🟨 |  |  |  |
| H01 | Atualizações de canais | 🟨 | ok | 01/12/2026 | publicações do canal seguido aparecem |
| H02 | Seguir / deixar de seguir | 🟨 | ok | 01/12/2026 | seguir pela busca; P seguiu o canal de teste pelo link |
| H03 | Descobrir/pesquisar | 🟨 | ok | 01/12/2026 | pesquisa pelo nome achou o canal conhecido |
| H04 | Reagir e votar | 🟨 |  |  |  |
| H05 | Criar e administrar canal | 🟨 | ok | 01/12/2026 | canal de teste criado, nome e foto mudados, texto e enquete publicados, P viu; canal apagado no fim |
| H06 | Silenciar / encaminhar / compartilhar link | 🟨 |  |  |  |
| I01 | Ver status | 🟨 | ok | 01/12/2026 | status de P aparece no Ponte |
| I02 | Reproduzir | 🟨 |  |  |  |
| I03 | Marcar como visto | 🟨 |  |  |  |
| I04 | Reagir e responder | 🟨 |  |  |  |
| I05 | Publicar status | 🟨 | ok | 01/12/2026 | status de texto publicado no Ponte; P vê |
| I06 | Privacidade do status | 🟨 |  |  |  |
| I07 | Quem viu meu status | 🟨 |  |  |  |
| I08 | Silenciar status de contato | 🟨 |  |  |  |
| I09 | Notificação de novo status | 🟨 |  |  |  |
| J01 | Chamada recebida | 🟨 | ok | 01/12/2026 | chamada de P atendida pelo aviso do Windows |
| J02 | Voz 1:1 (originar e receber) | 🟨 | ok | 01/12/2026 | voz 1:1 nos dois sentidos, sem eco no alto-falante do PC |
| J03 | Vídeo 1:1 | 🟨 | ok | 01/12/2026 | vídeo 1:1, câmera desligada e religada no meio; qualidade boa em P (720p) |
| J04 | Chamada em grupo | 🟨 | ok | 01/12/2026 | chamada no grupo de teste; destaque de quem fala acompanha P |
| J05 | Controles | 🟨 | ok | 01/12/2026 | mudo e desligar nos dois lados |
| J06 | Compartilhar tela | 🟨 | ok | 01/12/2026 | compartilhar uma janela: P vê só a janela |
| J07 | Links de chamada / sala de espera | 🟨 | falha → corrigido | 01/12/2026 | link de vídeo ok; o de voz não abria no celular: o Ponte gerava `call.whatsapp.com/audio/…`, e o celular só abre `/voice/…`. Corrigido (links antigos com `/audio/` continuam aceitos ao colar). Conferido na 0.1.0 publicada: link de voz abre no celular |
| J08 | Histórico de chamadas | 🟨 | ok | 01/12/2026 | histórico com direção e horário, incluindo chamada feita pelo celular de teste |
| J09 | Transferir chamada entre dispositivos | ⬜ |  |  |  |
| J10 | Reações e levantar a mão | 🟨 | ok | 01/12/2026 | reações e mão levantada no grupo |
| J11 | Voz ↔ vídeo, adicionar participante | 🟨 | ok | 01/12/2026 | pedido de vídeo durante chamada de voz |
| J12 | Encerrar para todos / remover participante | 🟨 |  |  |  |
| J13 | Qualidade e resiliência | 🟨 |  |  |  |
| J14 | Silenciar chamadas desconhecidas | 🟨 |  |  |  |
| K01 | Visto por último e online | 🟨 | ok | 01/12/2026 | visto por último e online em "Ninguém": P deixou de ver; voltou ao normal |
| K02 | Foto do perfil | 🟨 | ok | 01/12/2026 | privacidade da foto aplicada: P perdeu a foto e recuperou |
| K03 | Recado | 🟨 | ok | 01/12/2026 | privacidade do recado aplicada em P |
| K04 | Confirmação de leitura | 🟨 | ok | 01/12/2026 | confirmação de leitura desligada: P não viu tiques azuis; religada |
| K05 | Quem pode me adicionar a grupos | 🟨 | ok | 01/12/2026 | quem pode adicionar a grupos: o celular de teste mostra o mesmo valor |
| K06 | Contatos bloqueados | 🟨 | ok | 01/12/2026 | P bloqueada (não consegue mandar mensagem, aparece em Contatos bloqueados) e desbloqueada |
| K07 | Temporizador padrão | 🟨 |  |  |  |
| K08 | Privacidade avançada | 🟨 |  |  |  |
| K09 | Bloqueio do app | 🟨 | ok | 01/12/2026 | Windows Hello e senha; nada aparece travado (Ctrl+L), nem no aviso do Windows |
| K10 | Verificação em duas etapas, mudar número, apagar conta | 🟨 |  |  |  |
| K11 | Criptografia local | 🟨 |  |  |  |
| K12 | Logs sem dados privados | 🟨 | ok | 01/12/2026 | log do dia (264 linhas) conferido por contagem, sem exibir conteúdo: nenhum número de telefone nem e-mail; os endereços aparecem só como marcadores (`<jid>`) |
| L01 | Perfil | 🟨 | ok | 01/12/2026 | nome, recado e foto trocados no Ponte e vistos no celular de teste e em P |
| L02 | Notificações | 🟨 |  |  |  |
| L03 | Aparência | 🟨 | ok | 01/12/2026 | papel de parede "Desenhos" (traços próprios) conferido; a pedido do usuário virou o padrão, com a opção "Liso" |
| L04 | Conversas | 🟨 |  |  |  |
| L05 | Armazenamento | 🟨 |  |  |  |
| L06 | Dispositivos conectados | 🟨 | falha → corrigido | 01/12/2026 | no celular, o Ponte aparecia em Aparelhos conectados sem nome nem plataforma: ia com o tipo UNKNOWN da biblioteca. Agora vai como aplicativo de computador (DESKTOP) com o nome "Ponte Messenger"; no código por número, o sistema vai como "Windows". Só vale para vinculações novas. Conferido na 0.1.0 publicada: o celular mostra o Ponte com nome |
| L07 | Idioma | 🟨 |  |  |  |
| L08 | Atalhos de teclado | 🟨 |  |  |  |
| L09 | Áudio e vídeo | 🟨 |  |  |  |
| L10 | Inicialização | 🟨 |  |  |  |
| L11 | Sobre, ajuda, licenças | 🟨 |  |  |  |
| L12 | Sair | 🟨 |  |  |  |
| M01 | Notificações nativas | 🟨 | ok | 01/12/2026 | aviso do Windows com nome e foto; resposta direta pelo aviso. Com o app fechado: clicar no aviso abre na conversa, e responder pelo aviso envia |
| M02 | Contador na barra de tarefas | 🟨 |  |  |  |
| M03 | Bandeja do sistema | 🟨 |  |  |  |
| M04 | Atalhos globais | 🟨 |  |  |  |
| M05 | Arrastar e soltar | 🟨 | ok | 01/12/2026 | para dentro (anexa) e para fora (foto da conversa vira arquivo na área de trabalho) |
| M06 | Compartilhar do Windows | 🟨 |  |  |  |
| M07 | Instância única | 🟨 |  |  |  |
| M08 | Não perturbe | 🟨 |  |  |  |
| M09 | Atualização automática | 🟨 | falha → corrigido | 01/12/2026 | 0.1.0 → 0.1.1 → 0.1.2 pelo próprio Ponte (baixou, conferiu a assinatura, instalou e reabriu). Duas falhas no caminho, corrigidas: o `latest.json` saía com BOM e o atualizador o recusava (aparecia "sem conexão"); e a busca automática só rodava uma vez por dia, ao abrir, contando até as buscas que falharam. Na 0.1.2 procura ao abrir e a cada 6 h |
| N01 | Meta AI | 🟨 |  |  |  |
| N02 | Recursos de WhatsApp Business | ⬜ |  |  |  |
| N03 | Listas de transmissão | 🟨 |  |  |  |
| N04 | Avatares | 🟨 |  |  |  |
| N05 | Conversas de terceiros (interoperabilidade UE) | 🟨 |  |  |  |

## Encerramento (01/12/2026)

Campanha encerrada por decisão do usuário depois dos blocos 1 a 9 e do teste de atualização: 69 itens conferidos,
6 defeitos achados e corrigidos (B01, D13, E04, J07, L06, M09, mais a sincronização de conta grande), e as versões
0.1.0, 0.1.1 e 0.1.2 publicadas. Os itens em branco não foram reprovados: ficam para o uso diário, e o que falhar vira
correção numa versão nova. Pendentes de propósito:

- **E07 (código de segurança):** segue escondido (`SECURITY_CODE_READY = false`) até ser comparado com o celular, o
  que pede uma chave de teste numa versão futura.
- **A02 e A05 (vincular por código, desvincular pelo celular):** não refeitos com o número de teste.

## Observações

- **Narrador (bloco 8):** lista de conversas lida com nome, última mensagem e não lidas; conversa e botões da chamada
  com nome falado. Sem falhas.
- **Câmera e tela de verdade:** as chamadas reais (J03, J06) já usaram a câmera e o compartilhamento de tela; os testes
  manuais `--ignored` da câmera e da tela ficam para quando o usuário pedir.

- **Atualizador:** a cada abertura registra erro ao buscar o `latest.json`, porque a versão ainda não está publicada
  (repositório privado). Esperado até a publicação. "Procurar atualizações" mostrava o erro cru do plugin em inglês
  ("Could not fetch a valid release JSON from the remote"); agora mostra uma frase em português.
- **Sincronização de conta grande:** a primeira sincronização de uma conta com muito histórico mostrou "erro no pool
  de conexões: timed out waiting for connection": cada bloco de histórico ia numa transação só e segurava o banco por
  10 a 15 s. Corrigido na 0.1.1 (blocos gravados em pedaços de 1 000 fatos, pool com 8 conexões e 40 s de espera).
- **Versões publicadas:** 0.1.0, 0.1.1 e 0.1.2 em 01/12/2026.
- **Repositório:** publicado como `WEG0N/Ponte-Messenger` (o GitHub troca o espaço por hífen); o endereço do
  `latest.json` acompanha o nome novo.

- **Contatos (E01):** a aba mostra a agenda do celular de teste (sincronizada pela conta Google, com pessoas que só
  falaram com a conta pessoal). É o comportamento oficial: o WhatsApp sincroniza a agenda do aparelho principal.
  Nenhum dado da conta pessoal chega ao Ponte.
