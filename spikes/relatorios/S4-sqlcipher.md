# S4 — Banco de protocolo cifrado (SQLCipher) com chave protegida por DPAPI

**Resultado: ✅ VIÁVEL** · 23/11/2026

## Pergunta

O `SqliteStore` do whatsapp-rust (Diesel + r2d2) funciona sobre SQLCipher no Windows, com a chave mestra protegida pelo
DPAPI do usuário? Os arquivos ficam realmente ilegíveis fora do app? Quanto custa em desempenho?

## Como foi testado

- Protótipo: [`spikes/s4-sqlcipher`](../s4-sqlcipher/src/main.rs).
- A biblioteca oferece um gancho próprio para isso: `SqliteDatabaseConfig::with_connection_init`, executado em **cada**
  conexão do pool antes de pragmas e migrações. Ele aplica `PRAGMA key` e verifica a chave com `SELECT count(*) FROM sqlite_master`.
- O SQLite vem do `libsqlite3-sys` 0.40 com `bundled-sqlcipher-vendored-openssl`, com o `bundled-sqlite` da lib desligado.
- Chave: 32 bytes aleatórios, selados com `CryptProtectData` (usuário atual, sem interface) e gravados em `master-key.dpapi`.
  É usada como chave bruta (`x'…'`), sem PBKDF2.
- Sem conta do WhatsApp: o teste usa as operações de armazenamento da lib (abrir, migrar, provisionar dispositivo, listar).

## Evidências (`spikes/s4-sqlcipher/logs/run.log`)

| Verificação | Resultado |
|---|---|
| SQLite linkado é SQLCipher | ✅ `cipher_version = "4.20.0 community"` |
| Chave selada com DPAPI; a chave em claro não aparece no blob | ✅ blob de 262 bytes |
| Abrir, migrar e provisionar dispositivo no banco cifrado | ✅ `device_id = 1`, abertura inicial com migrações em **62 ms** |
| "Reinício": chave recuperada só a partir do blob DPAPI | ✅ bytes idênticos |
| Reabrir com a chave certa | ✅ dispositivo encontrado, **12,6 ms** |
| Chave errada é recusada | ✅ (`hmac check failed for pgno=1` → erro de conexão) |
| Sem chave é recusado | ✅ |
| Cabeçalho do arquivo não é `SQLite format 3` | ✅ `89 aa f7 ac …` |
| Marcador de texto gravado no banco **não** aparece em nenhum arquivo | ✅ |
| Controle: a mesma varredura **encontra** o marcador num banco sem cifra | ✅ (prova que a varredura funciona) |
| 5 000 inserts numa transação: puro × SQLCipher | 14,2 ms × 17,4 ms → **+22 %** |

## Problemas encontrados no caminho

1. **Perl.** O OpenSSL vendorizado precisa de um Perl nativo do Windows; o Perl do Git não tem os módulos necessários.
   Resolvido com Strawberry Perl 5.42.3.1 portátil (checksum SHA-256 conferido) em `tools/`. Os runners Windows do GitHub Actions já trazem Strawberry Perl.
2. **Caminho com acentos.** O build script do `openssl-sys` lê a saída do pré-processador como UTF-8, e o caminho
   "<nome com acento>" sai em CP-1252, gerando um pânico `FromUtf8Error`. Contornado com `CARGO_TARGET_DIR` em caminho só ASCII,
   pelo nome curto 8.3. **Vale para todo build do Ponte nesta máquina.**
3. **Tempo de build.** O OpenSSL leva ~30 min, porque o `nmake` compila um arquivo por vez. O build total do S4 levou 44 min.
   No CI isso exige cache; também é possível trocar o vendored pelo OpenSSL pré-compilado do vcpkg.

## Comportamentos a tratar no produto

1. **Chave errada demora ~25 s para falhar.** O pool r2d2 tenta de novo com espera crescente (0,4 → 12,8 s) antes de desistir.
   O app deve **validar a chave numa conexão avulsa antes de criar o pool** e falhar na hora, com mensagem clara.
2. **O SQLCipher escreve erros direto no stderr** (`ERROR CORE sqlcipher_page_cipher …`). Configurar `PRAGMA cipher_log_level = NONE`
   (ou direcionar para o `tracing`) para manter a regra de logs controlados.
3. **Custo +22 % em escrita** com chave bruta: aceitável. A leitura e a abertura (12,6 ms) não preocupam.

## Implicações para a arquitetura

- **Confirma** o desenho do §5.3 da análise: `protocol.db` e `app.db` cifrados com SQLCipher e chave mestra protegida por DPAPI.
- **Não é preciso backend próprio**: o gancho `with_connection_init` da lib é suficiente.
- O crate `security` do Ponte fica responsável por: gerar e selar a chave, validá-la antes do pool, rotacioná-la (`PRAGMA rekey`) e
  apagar os dados no logout.
- O mesmo `libsqlite3-sys` com SQLCipher serve para o `app.db` (Diesel), sem conflito de linkagem, porque as features se unificam.

## Conclusão

**Viável.** O banco da biblioteca roda cifrado sem modificação, com custo pequeno, e a chave fica protegida pelo Windows.
Os três ajustes acima são de produto, não de viabilidade.
