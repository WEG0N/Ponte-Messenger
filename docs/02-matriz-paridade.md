# Matriz de paridade funcional — WhatsApp oficial para Windows

> Versão 0.1 · 23/11/2026 · Fase 1 (análise); status atualizados até a 0.1.12 (07/12/2026).
> Documento vivo: o status de cada linha é atualizado a cada entrega.

## Como ler esta matriz

**Premissa importante sobre a referência.** Desde a versão beta 2.2569 (jul/2025) o WhatsApp para Windows
deixou de ser um app nativo UWP/WinUI e passou a ser um *wrapper* WebView2 do WhatsApp Web. Na prática,
a referência funcional atual do "app Windows" é muito próxima do WhatsApp Web, acrescida de integração com o
sistema (notificações, bandeja, inicialização, bloqueio do app). Por isso, várias linhas estão marcadas
🔎 — precisam ser confirmadas **manualmente**, na versão instalada do app oficial, durante a Fase 1
(roteiro de verificação no fim deste documento). Não presumimos que algo disponível no celular, no WhatsApp
Web ou na biblioteca esteja automaticamente no app Windows.

| Coluna | Legenda |
|---|---|
| **Oficial Win** | ✅ disponível · ⚠️ disponível com limitação · 📱 só no celular (o desktop é dispositivo vinculado) · 🔎 verificar na versão atual |
| **whatsapp-rust** (v0.7.0) | ✅ documentado · ◐ parcial/indireto · ❌ não encontrado · 🧩 responsabilidade do app (a lib não faz por design) · ? não confirmado |
| **Status** | ⬜ não iniciado · 🟨 em andamento · 🟩 concluído e validado em conta real · 🟥 bloqueado (limitação documentada) |

"Concluído" (🟩) exige: teste automatizado + validação na conta de homologação + critério de aceitação cumprido.
Interface existente não conta como concluído.

---

## A. Conexão, vinculação e sessão

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| A01 | Vincular por QR code | QR renovado automaticamente; após leitura no celular, sessão criada | ✅ | ✅ `PairingQrCode`, `PairSuccess` | Tela de QR, renovação, tratamento de `PairingQrCodesExhausted` | Core, UI | Vincula conta real em < 10 s após leitura; QR expira e renova | 🟨 implementado (Fase 3); validação real na Fase 15 |
| A02 | Vincular por número de telefone (código) | Digitar número, exibir código de 8 caracteres | ✅ | ✅ `PairingCode*` | Formulário com DDI, contagem regressiva | A01 | Vincula sem câmera; erro claro para número inválido | 🟨 implementado (Fase 3); validação real na Fase 15 |
| A03 | Sessão persistente | Reabrir o app sem novo QR | ✅ | ✅ (SqliteStore) | Chave de criptografia do banco via DPAPI | K12 | Reinício da máquina mantém sessão | 🟨 implementado (Fase 3); validação real na Fase 15 |
| A04 | Reconexão inteligente | Reconectar após queda de rede/suspensão, com backoff | ✅ | ✅ `Connected/Disconnected` | Detector de rede do Windows, backoff exponencial com jitter, indicador na UI | Core | Wi-Fi desligado 5 min → reconecta < 5 s após volta, sem perda/duplicação | 🟨 implementado (Fase 3); validação real na Fase 15 |
| A05 | Desvinculação remota | Celular remove o dispositivo → app volta ao QR e apaga dados sensíveis | ✅ | ✅ `LoggedOut` | Rotina de limpeza segura (chaves, banco, mídia opcional) | K12 | Remover no celular → app limpo em < 5 s | 🟨 implementado (Fase 3); validação real na Fase 15 |
| A06 | Sessão substituída / conflito | Aviso quando a sessão é aberta em outro lugar | ✅ | ✅ `StreamReplaced` | Diálogo "usar aqui" | A04 | Não entra em loop de reconexão | 🟨 implementado (Fase 3); validação real na Fase 15 |
| A07 | Cliente desatualizado / restrição de conta | Avisar versão rejeitada, banimento temporário, restrição 463 | ✅ | ✅ `ClientOutdated`, `TemporaryBan`, `ReachoutTimelockUpdate` | Telas de estado, link para atualização do nosso app | M10 | Mensagem clara, sem crash, sem reenvio agressivo | 🟨 implementado (Fase 3); validação real na Fase 15 |
| A08 | Sincronização inicial e offline | Carregar conversas recentes e mensagens recebidas offline | ✅ | ✅ `HistorySync`, `OfflineSync*` | Materialização em banco próprio, barra de progresso | S (sync) | 1ª sincronização usável em < 60 s com 1 000 conversas | 🟨 implementado (Fase 4); validação real na Fase 15 |
| A09 | Vinculação por passkey | Vincular com passkey do celular | 🔎 | ◐ feature `passkey` (exige autenticador do app) | Integração Windows Hello/WebAuthn | — | Avaliar após A01/A02 | ⬜ adiado: a passkey fica no celular; no Windows exige o modo híbrido do WebAuthn (Windows 11) e assinar como o WhatsApp Web, o que o Ponte não faz (Fase 14b) |
| A10 | Várias contas no mesmo app | Alternar entre contas | 🔎 | ◐ (um `Client` por conta) | Perfis isolados (banco/chaves por conta) | A03 | Só se confirmado no oficial; senão, extra opcional | 🟨 até cinco contas, cada uma na sua pasta (chave, banco, mídia, configurações), uma em uso por vez; trocar e adicionar reabrem o app (Fase 14b) |

## B. Lista de conversas e organização

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| B01 | Lista de conversas | Ordenada por atividade; prévia, horário, ícone de recibo, contador de não lidas, digitando | ✅ | 🧩 (eventos brutos; chat-store não incluso) | Materializador de conversas, lista virtualizada | S, store | 5 000 conversas rolam a 60 fps; atualização < 100 ms após evento | 🟨 implementado (Fase 4), sem recibo/digitando (Fase 5); validação real na Fase 15 |
| B02 | Fixar conversa | Até 3 fixadas no topo, sincronizado | ✅ | ✅ `PinUpdate` + ação | — | B01 | Fixar no app reflete no celular e vice-versa | 🟨 implementado (Fase 4); validação real na Fase 15 |
| B03 | Arquivar | Arquivar/desarquivar; opção "manter arquivadas" | ✅ | ✅ `ArchiveUpdate`, `UnarchiveChatsSettingUpdate` | Tela "Arquivadas" | B01 | Sincroniza nos dois sentidos | 🟨 implementado (Fase 4); "manter arquivadas" na Fase 11; validação real na Fase 15 |
| B04 | Silenciar conversa | 8 h / 1 semana / sempre | ✅ | ✅ `MuteUpdate` | Supressão de notificação/badge | M01 | Conversa silenciada não notifica; expira no prazo | 🟨 implementado (Fase 4); supressão de notificação na Fase 7; validação real na Fase 15 |
| B05 | Marcar como lida/não lida | Manualmente e ao abrir | ✅ | ✅ `MarkChatAsReadUpdate` | Respeitar confirmação de leitura (K04) | C13 | Estado igual em todos os dispositivos | 🟨 implementado (Fase 4); marcar ao abrir com confirmação de leitura (Fase 5); validação real na Fase 15; ao abrir, a divisória "N mensagens não lidas" e o botão para voltar a ela, mais o botão de ir para as mais recentes (0.1.12) |
| B06 | Apagar / limpar conversa | Apagar conversa ou só mensagens (manter favoritas opcional) | ✅ | ✅ `DeleteChatUpdate`, `ClearChatUpdate` | Limpeza de mídia associada | D16 | Sincroniza; mídia removida do disco | 🟨 baixar sozinho por tipo (fotos, áudios, vídeos, documentos); mídia expirada pedida de novo ao aparelho de origem (Fase 14b) |
| B07 | Filtros | Tudo · Não lidas · Favoritos · Grupos | ✅ | 🧩 (dados locais) | Consultas indexadas | B01, B09 | Troca de filtro < 50 ms | 🟨 Tudo/Não lidas/Grupos (Fase 4); Favoritos depende de B09 |
| B08 | Listas personalizadas | Criar listas próprias de conversas | 🔎 | ? | Depende de existir sincronização no protocolo | B07 | Confirmar oficial + protocolo | 🟨 criar, apagar, pôr e tirar conversas; filtro na lista de conversas; sincroniza como etiqueta tipo lista (Fase 14b) |
| B09 | Favoritos | Contatos/grupos favoritos | ✅ | ✅ `FavoritesUpdate` | — | B07 | Sincroniza | 🟨 filtro e menu, sincronizados com o celular pela ação "favorites" (Fase 14b) |
| B10 | Conversas trancadas | Pasta de conversas trancadas com código secreto | 🔎 | ✅ `LockChatUpdate` (estado) | Desbloqueio com código secreto | K10 | Confirmar comportamento no desktop | 🟨 trancar pelo menu; pasta à parte com Windows Hello ou senha do app; fora da lista, da busca e da prévia dos avisos (Fase 14b) |
| B11 | Rascunhos | Texto não enviado preservado por conversa | ✅ | 🧩 | Persistência local | C01 | Rascunho sobrevive a reinício | 🟨 rascunho por conversa, sobrevive a reinício (Fase 5) |
| B12 | Mensagem para si mesmo | Conversa com o próprio número | ✅ | ✅ | Destaque na lista | C01 | Envio e sync com celular | 🟨 "Você (mensagem para você)" no topo dos contatos abre a conversa com o próprio número, e a lista mostra esse nome (Fase 14b); conferir com o celular na Fase 15 |
| B13 | Nova conversa | Por contato, número ou grupo | ✅ | ✅ `is_on_whatsapp` | Diálogo de nova conversa | E02 | Número sem WhatsApp → aviso | 🟨 por número (confere se tem WhatsApp) e pelo contato (Fase 5); validação real na Fase 15 |

## C. Mensagens e interação

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| C01 | Enviar/receber texto | Tempo real, ordem correta, sem duplicação | ✅ | ✅ | Fila de saída persistente, idempotência por (chat, remetente, id) | S, store | p95 de entrega < 1 s na mesma rede; 0 duplicatas em 10 000 msgs de teste | 🟨 fila de saída idempotente; 10 000 msgs com quedas: 0 perdas/0 duplicatas (Fase 5); validação real na Fase 15 |
| C02 | Formatação de texto | `*negrito*` `_itálico_` `~tachado~` ` ```mono``` `, código inline, listas, citação `>` | ✅ | 🧩 (texto puro) | Parser/renderizador e atalhos no compositor | Compositor | Render idêntico ao oficial nos casos de teste | 🟨 negrito, itálico, tachado, código, listas, citação (Fase 5); validação real na Fase 15 |
| C03 | Responder (citar) | Responder mensagem específica; clicar pula para a original | ✅ | ✅ (contextInfo) | Navegação até a mensagem citada, carregando histórico | C33 | Citação mostra autor, prévia e mídia | ✅ responder com citação (Fase 5); clicar na citação pula até a original e a destaca, carregando páginas antigas se preciso (Fase 14b) |
| C04 | Responder em privado | A partir de grupo, responder no privado | ✅ | ✅ | Ação no menu | C03 | — | ✅ "Responder em particular" no menu da mensagem de grupo abre a conversa com a pessoa citando a mensagem do grupo (texto, voz, arquivo e figurinha); a citada mostra de qual grupo veio (Fase 14b) |
| C05 | Encaminhar | Para várias conversas; rótulo "Encaminhada"/"Encaminhada com frequência" | ✅ | ✅ | Diálogo multi-seleção, limite oficial de destinos | C01 | Encaminhamento de mídia sem novo download | 🟨 encaminhar texto e mídia (sem subir de novo) para até 5 conversas, rótulo "Encaminhada" (Fase 6e) e "Encaminhada com frequência" a partir de 5 encaminhamentos, com a contagem levada adiante ao reencaminhar (0.1.11) |
| C06 | Editar mensagem | Dentro do prazo oficial (~15 min); rótulo "Editada" | ✅ | ✅ | Bloquear fora do prazo | C01 | Edição aparece no celular; recebidas atualizam no lugar | 🟨 editar em 15 min, "Editada" (Fase 5); validação real na Fase 15 |
| C07 | Apagar para mim | Remove localmente e sincroniza | ✅ | ✅ | — | B06 | Sincroniza | 🟨 apagar para mim, não volta pelo histórico (Fase 5); "Desfazer" por alguns segundos antes de apagar de verdade, também ao arquivar e ao sair de grupo (0.1.12) |
| C08 | Apagar para todos | Dentro do prazo; admin apaga em grupo | ✅ | ✅ (revoke) | "Mensagem apagada" | F04 | Prazo e permissão respeitados | 🟨 apagar para todos em 2 dias, conteúdo sai do disco (Fase 5); admin apaga a de outros em grupo (Fase 8); "Apagada pelo admin Ana" quando um admin apaga a mensagem de outra pessoa (Fase 14b) |
| C09 | Reações | Reagir, trocar, remover; ver quem reagiu | ✅ | ✅ | Picker rápido + completo | C30 | Reação chega antes da mensagem original → aplicada depois | 🟨 reagir, trocar, remover, contagem (Fase 5); quem reagiu e seletor completo de emojis na reação |
| C10 | Menções | `@contato` em grupos; destaque e notificação | ✅ | ✅ | Autocompletar no compositor | F09 | Menção notifica mesmo com grupo silenciado (comportamento oficial) | 🟨 "@" sugere participantes, envio com a lista de citados, "@Nome" destacado, aviso mesmo com grupo silenciado (Fase 8) |
| C11 | Fixar mensagem | 24 h / 7 dias / 30 dias; barra de fixadas | ✅ | ✅ | Barra no topo da conversa | C01 | Expiração correta; permissões de grupo | 🟨 fixar por 24 h, 7 dias ou 30 dias e desafixar pelo menu da mensagem; faixa no topo com até três fixadas (clique leva à mensagem); fixações vindas do celular e de outras pessoas (Fase 14b); conferir com o celular na Fase 15 |
| C12 | Mensagens favoritas | Marcar estrela; tela de favoritas | ✅ | ✅ `StarUpdate` | Tela global e por conversa | store | Sincroniza | 🟨 favoritar/desfavoritar sincronizado (Fase 5); tela de favoritas: a estrela no topo da lista mostra as favoritas de todas as conversas (ou de uma, pelo filtro), e clicar abre a conversa já na mensagem (0.1.12) |
| C13 | Recibos | Enviado ✓, entregue ✓✓, lido (azul), reproduzido; "Dados da mensagem" com lido por em grupos | ✅ | ✅ (read/delivery/played) | Tela de dados da mensagem | K04 | Estados corretos em 1:1 e grupo | 🟨 relógio/✓/✓✓/lida em 1:1 (Fase 5); em grupo, agregado por participante e "Dados da mensagem" (Fase 8) |
| C14 | Digitando / gravando | Indicadores enviados e recebidos | ✅ | ✅ `ChatPresence` | Debounce de envio | C01 | Some após inatividade | 🟨 digitando/gravando enviado e recebido (Fase 5) |
| C15 | Mensagens temporárias | 24 h / 7 d / 90 d por conversa; padrão global | ✅ | ✅ `DisappearingModeChanged` | Expiração local agendada | K08 | Mensagem some no prazo; mídia apagada | 🟨 ligar e desligar por conversa (contato e grupo), aviso no topo e linha na conversa, temporizador vindo do celular, do grupo e do histórico, mensagens enviadas com o prazo e apagadas daqui ao vencer (com a mídia) (Fase 14b); "manter na conversa" pendente; conferir com o celular na Fase 15 |
| C16 | Visualização única | Oficial: no desktop **não abre** (mostra aviso para abrir no celular) | ⚠️ 🔎 | ✅ (recebe) | Placeholder fiel ao oficial; nunca persistir o conteúdo | D | Conteúdo nunca gravado em disco | 🟨 recebida aparece como "Foto/Vídeo de visualização única · abra no celular", sem conteúdo nem legenda gravados; enviar foto ou vídeo com visualização única pela prévia de envio (Fase 14b); conferir no celular na Fase 15 |
| C17 | Enquetes | Criar, votar, ver resultados e votantes | ✅ | ✅ (criar, votar, decifrar; quiz) | UI de enquete | C01 | Voto sincroniza com celular | 🟨 criar (escolha única ou várias), votar e mudar o voto, receber enquetes e votos decifrados, resultado com barras e quem votou (Fase 14b); quiz e enquetes de canal pendentes; voto com celular a validar na Fase 15 |
| C18 | Eventos | Criar evento em grupo, confirmar presença | 🔎 | ? | Depende de suporte na lib | F | Confirmar oficial e lib | 🟨 ver, responder (Vou/Talvez/Não vou) e criar em grupos; respostas cifradas pela biblioteca (Fase 14b). Falta conferir no celular |
| C19 | Prévia de links | Gerar ao enviar; exibir ao receber; respeitar "desativar prévias" | ✅ | ◐ (envio de metadados) | Fetch HTTP no Rust com limites (tamanho, timeout, sem cookies) | K09 | Não faz requisição quando desativado | 🟨 exibir ao receber (título, descrição, miniatura e site; clicar abre no navegador) e gerar ao enviar: o primeiro link digitado ganha prévia de título e descrição acima do campo, com "×" para mandar sem ela; a busca não acontece com as prévias desativadas (K08), recusa endereços da rede local e tem limite de tempo e de tamanho (Fase 14b); miniatura no envio pendente |
| C20 | Mensagens indecifráveis | "Aguardando esta mensagem" + recuperação automática | ✅ | ✅ `UndecryptableMessage` + retry | Substituir placeholder quando chegar | S | Placeholder resolvido após retry | 🟨 "Aguardando esta mensagem" quando a mensagem chega e não dá para decifrar (a biblioteca pede o reenvio sozinha); a de verdade toma o lugar com o mesmo id, em qualquer ordem, também na prévia da lista (Fase 14b) |
| C21 | Mensagens de sistema | Grupo criado, membro entrou, código de segurança mudou, número mudou | ✅ | ✅ `GroupUpdate`, `IdentityChange`, `ContactNumberChanged` | Renderização na linha do tempo | F10 | Todos os tipos mapeados | 🟨 mudanças de grupo (histórico e ao vivo) como linhas de sistema (Fase 8); código de segurança e número mudou pendentes |
| C22 | Seleção múltipla | Selecionar várias para apagar/encaminhar/favoritar/copiar | ✅ | 🧩 | Modo de seleção | C05–C12 | — | ✅ "Selecionar" no menu da mensagem; com várias marcadas: copiar (com hora e autor), favoritar, encaminhar e apagar para mim (Fase 14b) |
| C23 | Tradução de mensagens | Tradução no dispositivo | 📱 | ❌ | Se existir no oficial: modelo local | — | Confirmar oficial | 📱 só no celular: a tradução de mensagens saiu em set/2025 para Android e iPhone e não existe no app oficial do Windows nem no WhatsApp Web (conferido em 01/12/2026); fora da paridade com o app de Windows |
| C24 | Contato (vCard) | Enviar/receber contatos; "conversar"/"adicionar" | ✅ | ✅ | Seletor de contatos | E01 | vCard válido no celular | 🟨 receber contato e vários contatos (vCard lido: nome, telefones, "Conversar" quando tem WhatsApp) e enviar um ou mais contatos da agenda (Fase 14b); "adicionar contato" vem com E06; conferir no celular na Fase 15 |
| C25 | Localização | Ver localização recebida (estática e em tempo real) | ✅ ver · 🔎 enviar | ✅ | Mapa (tiles OSM com atribuição) ou abrir no navegador | — | Ver: obrigatório; enviar: só se confirmado | 🟨 ver localização recebida (fixa e a última posição da em tempo real), com "Abrir no mapa" no navegador (OpenStreetMap) (Fase 14b); enviar: não há no app oficial do computador |
| C26 | Mensagens de empresas | Botões, listas, catálogos (exibição) | ⚠️ | ◐ | Renderizadores por tipo; fallback textual | N02 | Nenhuma mensagem "em branco" | 🟨 botões, listas e modelos aparecem com o texto e as opções embaixo; tocar responde à empresa e botão de link abre o endereço (Fase 14b); fluxos interativos novos só como texto; catálogos não; conferir com conta comercial na Fase 15 |
| C27 | Colar / arrastar e soltar | Colar imagem/arquivo; arrastar do Explorer | ✅ | 🧩 | Handler de drop e clipboard | D | Arquivos múltiplos com prévia | 🟨 arrastar e soltar, seletor de arquivos e colar imagem (Fase 6); texto muito grande colado oferece ir como arquivo .txt (0.1.12) |
| C28 | Emojis | Picker com busca, tons de pele, recentes; substituição `:)` opcional | ✅ | 🧩 | Fonte de emoji própria (Noto/Twemoji, licença livre) | — | Bandeiras e emojis novos renderizam no Windows | 🟨 seletor de emojis no compositor com recentes, categorias e busca em português e inglês (Fase 14b) |
| C29 | Busca na conversa | Buscar texto; navegar resultados; filtrar por data | ✅ | 🧩 | FTS5 local | store | < 100 ms em 100 000 mensagens | 🟨 FTS5 por conversa no núcleo (Fase 5); campo de busca na conversa com anterior/próximo (Enter/Shift+Enter), lista de resultados e ir para uma data pelo calendário (0.1.11) |
| C30 | Busca global | Conversas, contatos, mensagens; filtros (não lidas, fotos, links, documentos…) | ✅ | 🧩 | FTS5 + índices por tipo | C29 | Resultados agrupados, < 150 ms | 🟨 busca global em conversas e mensagens, sem acentos, com trecho destacado (Fase 5) e filtros por tipo (fotos, vídeos, links, documentos, áudios) |
| C31 | Carregar histórico antigo | Rolar para cima carrega mensagens antigas (incluindo pedido ao celular) | ✅ | ✅ (history sync on demand) | Paginação, placeholders | A08 | Rolagem contínua sem saltos | 🟨 rolar para cima pagina o que está guardado; no começo da conversa, "Carregar mensagens mais antigas do celular" pede 50 de cada vez ao celular, e elas chegam pelo histórico (Fase 14b); conferir com o celular na Fase 15 |
| C32 | Respostas rápidas / etiquetas (Business) | Para contas Business | ✅ (conta Business) | ✅ `QuickReplyUpdate`, `Label*` | UI condicional ao tipo de conta | N02 | Testado com conta Business | 🟨 etiquetas comerciais (com cor) no filtro e no menu da conversa; respostas rápidas com "/" na caixa de texto e criadas, editadas e apagadas nas configurações; só aparecem quando a conta tem etiquetas comerciais ou respostas rápidas; conferir com conta Business na Fase 15 (Fase 14b); em conta comum, respostas prontas pessoais com "/", guardadas só neste computador (0.1.11) |

## D. Mídia, documentos, áudio e figurinhas

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| D01 | Imagens | Enviar/receber, legenda, qualidade HD, miniatura borrada até carregar | ✅ | ✅ upload/download | Geração de miniatura JPEG, cache, protocolo `media://` | store, security | Envio de 20 MB sem travar UI | 🟨 receber (6a) e enviar com legenda, miniatura e dimensões (6b); álbum; qualidade Padrão (até 1600 px) ou HD (até 4096 px) na prévia de envio, lembrada no computador (0.1.11) |
| D02 | Álbuns | Agrupar várias fotos/vídeos | ✅ | ✅ (album send) | Grade de álbum | D01 | Álbum aparece agrupado no celular | 🟨 grade 2×2 com "+N" ao receber; envio de várias como álbum (mensagem pai + itens vinculados). Falta conferir no celular (Fase 15) |
| D03 | Vídeos | Enviar/receber; reprodução com busca (seek) sem baixar tudo | ✅ | ✅ | Transcodificação H.264/AAC (Media Foundation), range requests | D01 | Vídeo de 100 MB inicia em < 2 s após download parcial | 🟨 receber com busca (6a) e enviar MP4 com miniatura e duração (6b); outros formatos vão como documento (transcodificação pendente) |
| D04 | GIFs | Enviar/receber (MP4 com gifPlayback); busca de GIFs | ✅ | ✅ (mensagem) | Busca exige provedor externo (chave de API própria) | D03 | Busca opcional, desativável | 🟨 recebe e toca em loop sem som; envia GIF do disco convertido em MP4 (Fase 14b). Sem busca de GIFs (exigiria serviço externo) |
| D05 | Documentos | Qualquer tipo até o limite oficial (2 GB); ícone, tamanho, páginas | ✅ | ✅ | Upload em streaming, verificação de hash, abrir com app padrão | security | 2 GB sem estourar RAM (< +50 MB) | 🟨 receber/salvar (6a) e enviar até 2 GB em fluxo, memória constante (6b) |
| D06 | Gravar mensagem de voz | Gravar, pausar/retomar, ouvir antes, descartar; OGG/Opus | ✅ | ✅ (envio PTT) | Captura nativa (cpal/WASAPI) + encoder Opus + forma de onda | J14 | Áudio toca no celular com waveform | 🟨 gravar e enviar OGG/Opus (libopus) com forma de onda, descartar (Fase 6d); pausar/retomar e ouvir antes de enviar (0.1.11) |
| D07 | Reproduzir voz | Velocidade 1×/1,5×/2×; player continua ao trocar de conversa; marcar reproduzido | ✅ | ✅ (played receipt) | Player global | D06 | Recibo "reproduzido" enviado | 🟨 ouvir com forma de onda e velocidade 1×/1,5×/2× (Fase 6); player único que continua ao trocar de conversa, com a barra "Tocando agora", e recibo "reproduzida" ao autor (0.1.11). Falta conferir o recibo no celular |
| D08 | Transcrição de voz | Transcrever áudio recebido no dispositivo | 🔎 | ✅ via whisper-rs 0.16 (whisper.cpp) | Whisper local (whisper.cpp), modelo baixado sob demanda | D07 | Opcional; zero RAM extra quando desativado | 🟨 transcrição local (Whisper base, sha256 conferido), desligada até ativar; 10 s de fala em 4,3 s; modelo só na memória durante a transcrição (Fase 9) |
| D09 | Vídeo-mensagem circular | Receber/reproduzir; gravar se o oficial permitir | ✅ ver · 🔎 gravar | ✅ (ptv) | Player circular | D03 | — | 🟨 vídeo-mensagem circular recebida (`ptv_message`) mostrada num círculo; um clique baixa e toca com som, outro pausa. Gravar e enviar: não (Fase 14b) |
| D10 | Figurinhas | Receber/enviar estáticas e animadas (WebP); animadas Lottie; favoritas; recentes; pacotes | ✅ | ✅ (sticker, sticker pack) | Renderizador Lottie, conversão para WebP 512×512 | D01 | Animadas rodam sem consumo excessivo (pausar fora da tela) | 🟨 receber estáticas e animadas WebP (Fase 6a); enviar pelo seletor (aba Figurinhas) com recentes e favoritas (Fase 14b); Lottie e pacotes da loja pendentes |
| D11 | Criador de figurinhas | Criar figurinha a partir de imagem (recorte, texto) | 🔎 | 🧩 | Editor + conversão | D10, D13 | — | 🟨 recorte quadrado (arrastar, aproximar) e texto; WebP 512×512 até 100 KB pelo WebView2 (Fase 14b); recortar o fundo e deixar só a pessoa, com o modelo do desfoque de fundo, no computador (0.1.11) |
| D12 | Visualizador de mídia | Tela cheia, zoom, navegação, salvar, encaminhar, ir para mensagem | ✅ | 🧩 | — | D01–D03 | Navegação por teclado | 🟨 tela cheia para fotos, salvar (Fase 6a); zoom e navegação pendentes |
| D13 | Editor antes de enviar | Cortar, girar, desenhar, texto, emoji | ✅ | 🧩 | Editor em canvas | D01 | Resultado idêntico ao preview | 🟨 desenhar, texto, recortar, girar e desfazer na prévia de envio (Fase 14b) |
| D14 | Câmera do PC | Tirar foto/vídeo pela webcam | ✅ | 🧩 | Captura de câmera | J05 | — | 🟨 foto e vídeo (até 1 min, MP4) pela webcam, para a prévia de envio (Fase 14b). Falta conferir o vídeo no celular |
| D15 | Mídia, links e documentos | Galeria por conversa | ✅ | 🧩 | Índices por tipo | C30 | Carrega sob demanda | 🟨 galeria por conversa (contato e grupo): mídia, documentos e links, com paginação (Fase 14b); documentos com miniatura e prévia: a 1ª página do PDF desenhada pelo leitor de PDF do Windows (decifrado só na memória) e imagens enviadas como documento (0.1.12) |
| D16 | Download automático e armazenamento | Regras por tipo; mídia expirada pedida de novo ao celular | ✅ | ✅ (media reupload) | Gerenciador de armazenamento | L05 | Reupload funciona para mídia > 30 dias | 🟨 baixar sozinho por tipo (fotos, áudios, vídeos até 16 MB, documentos até 8 MB) e mídia expirada no servidor pedida de novo ao aparelho de origem (Fase 14b) |

## E. Contatos e perfis

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| E01 | Lista de contatos | Contatos sincronizados do celular | ✅ | ✅ `ContactUpdated`, `ContactUpdate` | Agenda local indexada | store | Bate com o celular | 🟨 implementado (Fase 4); validação real na Fase 15 |
| E02 | Pesquisa de contatos | Nome, número, recado | ✅ | 🧩 | FTS | E01 | < 50 ms | 🟨 nome e número (Fase 4); recado com E04 |
| E03 | Fotos de perfil | Exibir e atualizar ao mudar | ✅ | ✅ `PictureUpdate` | Cache com expiração, lazy load | D | Não baixa foto fora da tela | 🟨 miniatura da foto de perfil sob demanda, cifrada, cache de 24 h, atualiza quando muda (Fase 6c) |
| E04 | Dados do contato | Recado, número, mídia/grupos em comum, mensagens temporárias, bloquear, denunciar | ✅ | ✅ `UserAboutUpdate` | Painel lateral | E01 | — | 🟨 painel do contato: foto, nome, número, recado do servidor, mídia/links/documentos, grupos em comum, bloquear (Fase 14b), mensagens temporárias e denunciar |
| E05 | Bloquear/desbloquear | A partir da conversa e da lista de bloqueados | ✅ | ✅ (blocking) | — | K07 | Sincroniza | 🟨 bloquear pelo menu da conversa e pela lista de bloqueados, que vem do servidor (Fase 11a); validação real na Fase 15 |
| E06 | Adicionar/editar contato pelo desktop | Salvar contato no WhatsApp | 🔎 | ? | Depende do protocolo | E01 | Confirmar | 🟨 salvar e renomear pelos dados do contato, sincronizado com o celular e a agenda dele (Fase 14b) |
| E07 | Código de segurança | Ver número de segurança/QR para verificar criptografia | ✅ | ◐ (chaves de identidade) | Cálculo do número de segurança | security | Igual ao exibido no celular | 🟨 código de 60 dígitos calculado como o libsignal (fingerprint numérico, 5200 rodadas de SHA-512 sobre as chaves de identidade), conferido com o vetor de teste oficial; a seção no painel do contato fica desligada até a Fase 15 comparar com o celular qual identificador o WhatsApp usa (número ou LID). Sem QR (Fase 14b) |
| E08 | Nomes de usuário | Exibir/buscar por @username (em lançamento em 2026) | 🔎 | ❌ não encontrado | Acompanhar lib / contribuir upstream | — | Bloqueado até suporte na lib | 🟨 buscar por @usuário na aba de contatos (busca experimental da biblioteca; conferir na Fase 15) |
| E09 | Perfil comercial | Exibir dados de empresa, verificação | ✅ | ✅ `BusinessStatusUpdate` | Painel | E04 | — | 🟨 exibir: descrição, categorias, endereço, e-mail e sites nos dados do contato (Fase 14b) |
| E10 | Denunciar | Denunciar contato/grupo/mensagem | ✅ | ? | Depende do protocolo | — | Confirmar | 🟨 mensagem, contato e grupo, com confirmação; denunciar e bloquear de uma vez (Fase 14b) |

## F. Grupos

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| F01 | Criar grupo | Nome, foto, participantes, mensagens temporárias | ✅ | ✅ | Assistente de criação | E01 | Grupo aparece no celular | 🟨 nome e participantes, recusas por privacidade (Fase 8); foto e mensagens temporárias pendentes |
| F02 | Editar nome, descrição, foto | Respeitando permissão "editar dados" | ✅ | ✅ | — | F05 | Sem permissão → ação desativada com motivo | 🟨 nome e descrição com a trava respeitada no núcleo (Fase 8); foto na Fase 9 |
| F03 | Adicionar/remover participantes | Respeitando privacidade de quem é adicionado (convite quando bloqueado) | ✅ | ✅ | Fluxo de convite quando a privacidade impede | K05 | Erros de privacidade tratados | 🟨 adicionar (até 20) e remover; recusa por privacidade com motivo e sugestão de convite (Fase 8) |
| F04 | Administradores | Promover/rebaixar | ✅ | ✅ | — | F03 | — | 🟨 promover e rebaixar; criador protegido (Fase 8) |
| F05 | Configurações do grupo | Editar dados, enviar mensagens, adicionar membros, aprovar novos membros | ✅ | ✅ | — | F04 | Sincroniza | 🟨 editar dados, enviar mensagens e aprovar novos membros (Fase 8); "quem adiciona" pendente; trocar e tirar a foto do grupo com o mesmo recorte do perfil (Fase 14b) |
| F06 | Link de convite | Gerar, copiar, revogar, QR; entrar por link | ✅ | ✅ (`get_invite_link`, `join_with_invite_code`, `get_invite_info`) | — | F01 | Entrar por link funciona | 🟨 ver, copiar e revogar o link; entrar por link com prévia (Fase 8); QR pendente |
| F07 | Pedidos de entrada | Aprovar/recusar | ✅ | ✅ (`get/approve/reject_membership_requests`) | — | F05 | — | 🟨 pedido aguardando aprovação; admin aprova/recusa (Fase 8) |
| F08 | Sair / apagar grupo | Sair, sair em silêncio (se oficial), apagar | ✅ | ✅ | — | — | — | 🟨 sair com confirmação; o compositor avisa que não participa mais (Fase 8) |
| F09 | Participantes | Lista, busca, papéis, "online agora" | ✅ | ✅ `GroupUpdate`, presença | Lista virtualizada (até 1 024 membros) | E | Grupo de 1 000 membros abre < 300 ms | 🟨 lista com papéis e busca, guardada cifrada e atualizada por aviso; 1 024 participantes abrem em 6,5 ms (Fase 8); "online agora" pendente |
| F10 | Histórico de alterações | Mensagens de sistema de mudanças | ✅ | ✅ `GroupUpdate` | — | C21 | — | 🟨 linhas de sistema com os nomes atuais (Fase 8) |
| F11 | Etiquetas de membro | Rótulos de membro no grupo | 🔎 | ? | — | F09 | Confirmar | 🟨 etiqueta ao lado do nome nas mensagens do grupo; pôr e tirar a minha nos dados do grupo (Fase 14b) |

## G. Comunidades

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| G01 | Ver comunidades | Aba/lista com grupos vinculados | ✅ | ✅ | Navegação dedicada | F | — | 🟨 botão Comunidades: lista e grupos de cada uma, avisos primeiro (Fase 8b); nome da comunidade acima do nome do grupo na lista de conversas, aprendido ao abrir o grupo ou a página da comunidade (Fase 14b) |
| G02 | Criar comunidade | Nome, descrição, foto | ✅ 🔎 | ✅ | — | G01 | — | 🟨 nome e descrição (Fase 8b); foto pendente |
| G03 | Gerenciar grupos vinculados | Vincular/desvincular/criar grupo dentro | ✅ | ✅ (subgroups) | — | G02 | — | 🟨 admin vincula grupo seu e desvincula (Fase 8b); criar grupo dentro da comunidade pendente |
| G04 | Avisos da comunidade | Grupo de avisos (só admins enviam) | ✅ | ✅ | — | G01 | — | 🟨 grupo de avisos abre como conversa; só admins enviam pela regra de grupo (Fase 8b) |
| G05 | Entrar em grupos da comunidade | Pedir/entrar | ✅ | ? | — | G01 | — | 🟨 entrar nos grupos da comunidade; com aprovação, aguarda (Fase 8b) |
| G06 | Sair / desativar comunidade | — | ✅ | ? | — | G01 | — | 🟨 sair da comunidade; desativar só para quem criou, com confirmação (Fase 8b) |

## H. Canais

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| H01 | Atualizações de canais | Lista de canais seguidos e publicações | ✅ | ✅ (newsletters, `NewsletterLiveUpdate`) | Aba "Atualizações" | store | — | 🟨 seção Canais na aba Status: seguidos, não lidas, publicações com reações e as anteriores sob demanda; fora da lista de conversas (Fase 8b); mídia das publicações só como legenda/prévia |
| H02 | Seguir / deixar de seguir | — | ✅ | ✅ | — | H01 | Sincroniza | 🟨 seguir pelo link com prévia, deixar de seguir com confirmação (Fase 8b) |
| H03 | Descobrir/pesquisar | Diretório por categoria/país | ✅ | ? | — | H01 | — | 🟨 pesquisar canais no diretório pelo nome e, com a busca vazia, os recomendados, pelas consultas do próprio WhatsApp Web que a biblioteca cataloga; os já seguidos vêm marcados; até 10 buscas por minuto (Fase 14b) |
| H04 | Reagir e votar | Reações e enquetes em canais | ✅ | ✅ | — | C09, C17 | — | 🟨 reações rápidas e contagem (Fase 8b); enquetes de canal pendentes (C17 cobre conversas e grupos) |
| H05 | Criar e administrar canal | Criar, publicar, admins, configurações | ✅ 🔎 | ? | — | H01 | — | 🟨 criar canal, editar nome, descrição e foto, apagar (dono) e publicar texto ou enquete (dono e administradores), com limite de 5 canais por dia e 30 publicações por hora. Limites da biblioteca: publicar foto ou vídeo (não tem o envio de mídia de canal, que vai sem cifra) e convidar administradores; fazer pelo celular (Fase 14b) |
| H06 | Silenciar / encaminhar / compartilhar link | — | ✅ | ? | — | H01 | — | 🟨 silenciar e copiar link (Fase 8b); encaminhar publicação pendente |

## I. Status

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| I01 | Ver status | Lista recentes/vistos/silenciados | ✅ | ✅ | Aba Status | store | — | 🟨 aba Status: meu status, recentes, vistos e silenciados, só 24 h (Fase 9) |
| I02 | Reproduzir | Texto, imagem, vídeo, áudio; progresso, pausa, próximo | ✅ | ✅ | Player de status | D | — | 🟨 texto com cor e fonte, foto e vídeo; progresso, pausa, anterior e próximo (Fase 9); áudio pendente |
| I03 | Marcar como visto | Respeita confirmação de leitura | ✅ | ✅ | — | K04 | — | 🟨 "visto" enviado ao abrir e sincronizado com o celular (Fase 9); respeitar a confirmação de leitura na Fase 11 |
| I04 | Reagir e responder | — | ✅ | ✅ (status reactions) | — | C09 | — | 🟨 resposta na conversa citando o status e reações rápidas (Fase 9) |
| I05 | Publicar status | Texto/mídia/voz | 🔎 | ✅ | Editor de status | D | Implementar só se oficial permitir (ou como extra documentado) | 🟨 texto (cores e fontes) e foto/vídeo com legenda (Fase 9); voz pendente |
| I06 | Privacidade do status | Meus contatos / exceto / somente | 🔎 | ✅ `StatusPrivacyUpdate` | — | K | — | 🟨 destinatários pela privacidade do celular (contatos, exceto, só com); sem privacidade conhecida não publica; mudar fica no celular (Fase 9) |
| I07 | Quem viu meu status | — | 🔎 | ✅ (receipts) | — | I05 | — | 🟨 "Visto por" com nomes (Fase 9) |
| I08 | Silenciar status de contato | — | ✅ | ? | — | I01 | — | 🟨 silenciar/reativar sincronizado com o celular (app-state) (Fase 9) |
| I09 | Notificação de novo status | — | 🔎 | ✅ | — | M01 | — | 🟨 o app oficial no Windows não avisa status novo; o Ponte também não (Fase 9) |

## J. Chamadas

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| J01 | Chamada recebida | Toque, notificação, aceitar/recusar — mesmo minimizado na bandeja | ✅ | ✅ `IncomingCall` (sinalização no build padrão) | Toast de chamada, toque, janela de chamada | M01 | Atende em < 2 s com app na bandeja | 🟨 aviso do Windows de chamada (toque em repetição, Atender/Recusar) e janela de chamada (Fase 10a); atender vídeo e grupo aqui (Fase 10b) |
| J02 | Voz 1:1 (originar e receber) | Áudio bidirecional E2E | ✅ | ✅ feature `voip` (MLow/Opus, SRTP, relay) | Captura/reprodução nativa + cancelamento de eco | J14 | 30 min sem queda; MOS subjetivo ≥ oficial | 🟨 voz 1:1 ligar/atender/desligar com Opus da biblioteca, microfone e alto-falante WASAPI e cancelamento de eco do Windows (Fase 10a); validação real na Fase 15 |
| J03 | Vídeo 1:1 | Vídeo bidirecional | ✅ | ◐ (app fornece/consome H.264 Annex-B) | Captura de câmera + encoder/decoder H.264 (Media Foundation) | J02 | 720p a 30 fps; CPU < 25 % em máquina de referência | 🟨 vídeo 1:1 ligar/atender/ligar câmera no meio, H.264 da Media Foundation, 640×480 a 15 qps, pedido de quadro-chave (Fase 10b); o protocolo vai no máximo a 720p a 20 qps (não há 30 qps); 720p20 e validação real na Fase 15; o vídeo de celular em pé chega em pé: cada quadro é girado pela orientação que o aparelho manda, e a imagem recebida aparece inteira (0.1.12) |
| J04 | Chamada em grupo | Até 32 participantes (limite atual) | ✅ | ✅ (máx. 32; só MLow) | Grade de vídeo, indicador de quem fala | J03 | 8 participantes estável | 🟨 voz em grupo ligar/atender com lista de participantes (MLow) (Fase 10b); vídeo em grupo em grade, um decodificador por participante, até 8 vídeos (Fase 10c); indicador de quem fala: volume de cada participante medido antes da mistura (alteração na biblioteca vendorizada, `SpeakerTracker`), com espera de 300 ms para trocar e 800 ms de silêncio para apagar (Fase 14b); teste com 8 na Fase 15 |
| J05 | Controles | Mudo, câmera on/off, trocar microfone/alto-falante/câmera durante a chamada | ✅ | 🧩 (app controla fontes) | Enumeração e troca a quente de dispositivos | J02 | Troca sem derrubar chamada | 🟨 mudo (avisa o outro lado) (Fase 10a); câmera on/off e escolha de microfone/alto-falante/câmera para a próxima chamada (Fase 10b); troca durante a chamada pendente |
| J06 | Compartilhar tela | Tela ou janela | ✅ | ◐ (só em grupo na lib; 1:1 não documentado) | Captura (Windows.Graphics.Capture) + H.264 | J03 | 1:1 → investigar/contribuir upstream | 🟨 em grupo e por link: tela principal (GDI, 1280×720 a 15 qps) no lugar da câmera, sem renegociar; aviso de quem compartilha (Fase 10c); 1:1 segue sem suporte na biblioteca; escolher o monitor ou uma janela de outro programa (Fase 14b) |
| J07 | Links de chamada / sala de espera | Criar link, aprovar quem entra | ✅ | ✅ (call links, waiting room até 128) | — | J04 | — | 🟨 criar link de voz/vídeo, prévia (quem criou, sala de espera), entrar por link, aprovar/recusar e ligar/desligar a aprovação (Fase 10c); validação real na Fase 15 |
| J08 | Histórico de chamadas | Aba Chamadas: perdidas, recebidas, feitas; ligar de novo | ✅ | ✅ `CallLogHistory` | Persistência local | store | Sincroniza histórico | 🟨 histórico local (perdidas, recebidas, feitas, duração) e ligar de novo (Fase 10a); histórico do celular sincronizado (app-state e vinculação) e ligar de novo para grupos (Fase 10c); validação real na Fase 15 |
| J09 | Transferir chamada entre dispositivos | Lançado em jul/2026 | 🔎 | ? | — | J02 | Confirmar | ⬜ limitação: a biblioteca não transfere chamadas entre aparelhos |
| J10 | Reações e levantar a mão | Em chamada | ✅ | ✅ (`Reaction`, `HandRaised`) | — | J04 | — | 🟨 seis reações e mão levantada em chamadas em grupo, mostradas na lista de participantes (Fase 10c) |
| J11 | Voz ↔ vídeo, adicionar participante | Durante a chamada | ✅ | ◐ | — | J04 | — | 🟨 ligar o vídeo numa chamada de voz e aceitar o pedido do outro lado (Fase 10b); chamar mais alguém e tocar de novo em chamadas em grupo (Fase 10c) |
| J12 | Encerrar para todos / remover participante | — | 🔎 | ❌ (não existe API na lib) | Contribuir upstream | J04 | Documentar limitação | 🟨 limitação documentada: a biblioteca não tem encerrar para todos nem remover participante (conferido na Fase 10c); o app não mostra botão falso |
| J13 | Qualidade e resiliência | Cancelamento de eco, supressão de ruído, reconexão de relay, silêncio detectado | ✅ | ◐ (`AudioSilent`, `RelayAllocateFailed`) | WebRTC APM (AEC3/NS/AGC) no Rust | J02 | Sem eco com alto-falante do notebook | 🟨 cancelamento de eco do Windows com atraso medido por correlação (até 400 ms) e falhas de relay encerrando a chamada (Fase 10a); NS/AGC desligados de propósito; diagnóstico sem conteúdo no log (quadros enviados e recebidos, níveis, codec, eventos de áudio silencioso da biblioteca), microfone e alto-falante reabertos sozinhos se o dispositivo cair, e "Testar alto-falante"/"Testar microfone" nas configurações (0.1.12) |
| J14 | Silenciar chamadas desconhecidas | Privacidade | 📱 🔎 | ? | — | K | Confirmar | 🟨 "Quem pode me ligar: só conhecidos" na privacidade (categoria `calladd`) (Fase 11a); conferir no celular na Fase 15 |

## K. Privacidade e segurança

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| K01 | Visto por último e online | Todos / contatos / exceto / ninguém | ✅ | ✅ (privacy) | — | — | Mudança aparece no celular | 🟨 visto por último (todos/contatos/ninguém) e online (todos/igual ao visto por último), lidos e gravados no servidor (Fase 11a); validação real na Fase 15 |
| K02 | Foto do perfil | Idem | ✅ | ✅ | — | — | — | 🟨 todos/contatos/ninguém (Fase 11a); "exceto…" mostrado quando vem do celular, editado lá |
| K03 | Recado | Idem | ✅ | ✅ | — | — | — | 🟨 todos/contatos/ninguém (Fase 11a); "exceto…" mostrado quando vem do celular, editado lá |
| K04 | Confirmação de leitura | Liga/desliga (afeta recibos e status) | ✅ | ✅ | — | C13 | — | 🟨 liga/desliga no servidor (Fase 11a); validação real na Fase 15 |
| K05 | Quem pode me adicionar a grupos | — | ✅ | ✅ | — | — | — | 🟨 todos/contatos/ninguém (Fase 11a) |
| K06 | Contatos bloqueados | Lista, adicionar, remover | ✅ | ✅ | — | E05 | — | 🟨 lista do servidor com nomes, bloquear (contatos ou menu da conversa) e desbloquear (Fase 11a) |
| K07 | Temporizador padrão | Mensagens temporárias padrão | ✅ | ✅ | — | C15 | — | 🟨 desligado/24 h/7 d/90 d no servidor; mudança feita no celular chega e fica guardada (Fase 11a) |
| K08 | Privacidade avançada | Desativar prévias de link, proteger IP em chamadas | ✅ 🔎 | ✅ `DisableLinkPreviewsUpdate` · ? proteger IP | — | C19, J | — | 🟨 desativar prévias de link sincronizado pelo app-state (Fase 11a); o app ainda não gera prévias (C19), então não há requisição a evitar; proteger IP em chamadas: a biblioteca não expõe |
| K09 | Bloqueio do app | Senha / Windows Hello ao abrir | ✅ | 🧩 | Windows Hello (UserConsentVerifier) + senha local com Argon2 | security | Conteúdo não visível antes de desbloquear | 🟨 Windows Hello (interop na janela do app) ou senha local em hash Argon2id, espera crescente depois de 5 erros, trava ao abrir, ao fechar para a bandeja, por tempo sem uso e "Bloquear agora"; travado: nada do app montado, mídia não servida e avisos sem texto (Fase 11b); Hello real e teste com o usuário na Fase 15 |
| K10 | Verificação em duas etapas, mudar número, apagar conta | Só no celular | 📱 | — | Mostrar orientação, sem botão falso | — | Documentado | 🟨 aviso na privacidade de que esses ajustes são só no celular, sem botão falso (Fase 11a) |
| K11 | Criptografia local | Banco e mídia cifrados em repouso | — (nosso requisito) | 🧩 | SQLCipher + chave DPAPI; mídia com XChaCha20 | security | Arquivos ilegíveis fora do app | 🟨 SQLCipher com chave protegida por DPAPI e mídia cifrada em disco (Fases 2–6); o smoke confere que o app.db não abre sem a chave |
| K12 | Logs sem dados privados | — | — | 🧩 | Redação obrigatória por tipo (JIDs, texto, chaves) | telemetry | Teste automatizado procura PII nos logs | 🟨 redação obrigatória de números, JIDs e chaves em toda saída de log, com testes (Fase 2) |

## L. Configurações

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| L01 | Perfil | Nome, foto (recorte), recado | ✅ | ✅ | Editor de foto | D13 | — | 🟨 nome (até 25), recado (até 139; vazio apaga) e foto recortada em quadrado 640 px, ou removida (Fase 11a); validação real na Fase 15 |
| L02 | Notificações | Por tipo (mensagens, grupos, chamadas, reações, status), prévia, sons | ✅ | 🧩 | — | M01 | — | 🟨 avisos de conversas, grupos e chamadas liga/desliga, prévia do texto e som (Fase 11b); reações e status como tipo próprio pendentes |
| L03 | Aparência | Tema claro/escuro/sistema, papel de parede, zoom/tamanho de fonte | ✅ | 🧩 | Tokens de design | UI | — | 🟨 paleta e tema (Fase 2) e tamanho da interface de 80 % a 150 % (Fase 11b); papel de parede pendente; tamanho do texto das mensagens separado do tamanho da interface (0.1.12) |
| L04 | Conversas | Enter envia, corretor ortográfico, substituição de emoji | ✅ | 🧩 | Corretor do WebView2 | C | — | 🟨 Enter envia (ou Ctrl+Enter) e corretor ortográfico liga/desliga (Fase 11b); substituição de emoji pendente |
| L05 | Armazenamento | Uso por conversa/tipo, limpar, download automático | ✅ | 🧩 | — | D16 | Valores conferem com o disco | 🟨 uso medido nos arquivos do disco, por tipo e por conversa, e liberar por tipo, conversa ou tudo, sem tocar na mídia ainda não enviada (Fase 11b); download automático pendente |
| L06 | Dispositivos conectados | Informativo (gerenciar só no celular) | ⚠️ | ✅ `DeviceListUpdate` | — | — | Sem ação falsa | 🟨 quantidade de aparelhos conectados (usync) e orientação para gerenciar no celular, sem ação falsa (Fase 11a) |
| L07 | Idioma | Seguir sistema ou escolher | ✅ | 🧩 | i18n (pt-BR, en no início) | UI | Todas as strings externalizadas | 🟨 interface em português e inglês (652 textos), seguindo o Windows ou escolhida em Configurações → Aparência; datas e números no idioma escolhido (Fase 12b); 147 mensagens de erro do núcleo e os avisos do Windows também traduzidos (Fase 12c); testes falham se surgir texto sem tradução |
| L08 | Atalhos de teclado | Mesmos atalhos do oficial + lista consultável | ✅ | 🧩 | Mapa de atalhos levantado do oficial | UI | Paridade com a lista oficial | 🟨 20 atalhos e lista consultável por Ctrl+/ e nas Configurações (Fase 12a); setas na lista de conversas (Fase 12c); conferir contra a lista oficial na Fase 15 |
| L09 | Áudio e vídeo | Dispositivos padrão, teste de microfone/câmera | ✅ | 🧩 | — | J05 | — | 🟨 microfone, alto-falante e câmera padrão das chamadas (Fase 10b); teste de microfone e câmera com o usuário presente |
| L10 | Inicialização | Iniciar com Windows, iniciar minimizado, fechar para a bandeja | ✅ | 🧩 | — | M03 | — | 🟨 abrir com o Windows (chave Run do usuário, sem administrador) e abrir só na bandeja (Fase 11b); fechar para a bandeja (Fase 7) |
| L11 | Sobre, ajuda, licenças | Versão, licenças de terceiros, aviso de não oficial | ✅ | 🧩 | Geração automática de licenças | — | — | 🟨 versão, aviso de cliente não oficial e licenças de 436 componentes gerados por `tools/licenses.py`, com busca; teste barra dependência só com licença copyleft (Fase 11b) |
| L12 | Sair | Desconectar e apagar dados locais | ✅ | ✅ | — | A05 | — | 🟨 implementado (Fase 3); validação real na Fase 15 |

## M. Integração com o Windows

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| M01 | Notificações nativas | Toast com foto, prévia, responder inline, marcar como lida; toast de chamada com atender/recusar | ✅ | 🧩 | WinRT ToastNotification com AUMID registrado pelo instalador | M10 | Resposta inline envia mensagem sem abrir janela | 🟨 aviso por conversa com prévia, contagem, responder pelo aviso e marcar como lida; sem aviso para silenciadas, arquivadas e conversa aberta (Fase 7); foto no aviso, chamadas e abrir com o app fechado (ativador COM) pendentes |
| M02 | Contador na barra de tarefas | Badge de não lidas | ✅ | 🧩 | Overlay icon / badge | B01 | — | 🟨 ponto no ícone da barra de tarefas e contagem no título (Fase 7) |
| M03 | Bandeja do sistema | Ícone com contador, menu, fechar para bandeja | ✅ | 🧩 | **Destruir o WebView ao ir para a bandeja** (economia de RAM) | perf | RAM na bandeja < 60 MB | 🟨 bandeja com contagem na dica, menu, fechar para a bandeja com o WebView destruído: 11 MB (Fase 7); menu da bandeja com o estado da conexão, "Não perturbe por 1 hora" e "Marcar tudo como lido" (0.1.12) |
| M04 | Atalhos globais | Ex.: mostrar/ocultar app | 🔎 | 🧩 | Plugin global-shortcut, configurável | L08 | — | 🟨 Ctrl+Alt+P traz o Ponte para a frente (opção, desligada por padrão; RegisterHotKey) (Fase 14b) |
| M05 | Arrastar e soltar | Do Explorer para a conversa; da conversa para o Explorer | ✅ | 🧩 | — | C27 | — | 🟨 do Explorador para a conversa (anexa) e da conversa para o Explorador ou a área de trabalho: arrasto nativo do Windows com uma cópia decifrada da mídia já baixada, apagada na próxima abertura (Fase 14b) |
| M06 | Compartilhar do Windows | Destino do "Compartilhar" do Windows | 🔎 | 🧩 | Exige pacote MSIX (share target) | M10 | Confirmar | 🟨 "Enviar para" do Windows (atalho do usuário, opção nas configurações); arquivos vão para a prévia da conversa escolhida. Painel Compartilhar exigiria MSIX (Fase 14b) |
| M07 | Instância única | Segundo clique foca a janela existente | ✅ | 🧩 | single-instance | — | — | 🟨 instância única: segundo clique foca a janela (Fase 2) |
| M08 | Não perturbe | Respeitar o modo Foco do Windows | ✅ | 🧩 | — | M01 | — | 🟨 silenciar avisos por um tempo e todo dia num horário (ex.: 22h às 7h), com conversas que avisam mesmo assim (exceções no painel da conversa, guardadas no banco cifrado) (0.1.11); o modo Foco do Windows segura os avisos sozinho |
| M09 | Atualização automática | Assinada, em segundo plano | ✅ (Store) | 🧩 | Updater assinado + canal estável/beta | Fase 14 | Assinatura inválida → recusa | 🟨 atualizador assinado (chave própria, `latest.json` nas versões publicadas no GitHub), confere e instala em segundo plano; assinatura inválida é recusada (Fase 14) |

## N. Outros recursos do ecossistema

| ID | Funcionalidade | Comportamento esperado | Oficial Win | whatsapp-rust | Implementação adicional | Dependências | Critério de aceitação | Status |
|---|---|---|---|---|---|---|---|---|
| N01 | Meta AI | Conversa com o assistente da Meta | 🔎 | ? | Recurso de servidor da Meta; no máximo exibir a conversa como chat comum | — | Avaliar; provável "indisponível" documentado | 🟨 conversa com a Meta AI aparece como conversa comum; recursos próprios dela são do celular (Fase 9) |
| N02 | Recursos de WhatsApp Business | Etiquetas, respostas rápidas, catálogo (ver) | ✅ (conta Business) | ✅ labels/quick replies · ? catálogo | UI condicional | C32 | Testado com conta Business | ⬜ etiquetas e respostas rápidas só aparecem em conta Business; depende de conta Business para validar (Fase 15) |
| N03 | Listas de transmissão | Criar/enviar | 📱 🔎 | ◐ (broadcast) | Só se o oficial permitir no desktop | — | Confirmar | 🟨 no desktop oficial não se cria lista; mensagens de lista chegam como conversa direta, o que já funciona (Fase 9) |
| N04 | Avatares | Criação no celular; exibir figurinhas de avatar | 📱 criar · ✅ exibir | ✅ (figurinha) | — | D10 | — | 🟨 criar avatar é só no celular; figurinhas de avatar aparecem como figurinhas (Fase 9) |
| N05 | Conversas de terceiros (interoperabilidade UE) | — | 🔎 (provável só celular) | ❌ | — | — | Documentar | 🟨 só no celular (documentado, Fase 9) |

---

## Roteiro de verificação manual (Fase 1)

Para cada linha 🔎: abrir a versão atual do WhatsApp para Windows (instalado pela Microsoft Store),
registrar a versão (Configurações → Ajuda), executar o fluxo e anexar captura de tela em `docs/paridade/evidencias/<ID>.png`.
Também registrar, para a mesma versão, a **lista completa de atalhos de teclado** (Ctrl+/ no app oficial) e o **menu de anexos**,
porque eles definem o escopo exato de L08 e do compositor.

Resultado esperado da Fase 1: nenhuma linha 🔎 restante; cada uma vira ✅, ⚠️, 📱 ou "não existe".
