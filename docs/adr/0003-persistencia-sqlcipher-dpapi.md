# ADR 0003 — Persistência cifrada: SQLCipher + chave mestra protegida por DPAPI

**Status:** Aceito · **Data:** 23/11/2026 · **Evidência:** [S4](../../spikes/relatorios/S4-sqlcipher.md)

## Contexto

Credenciais, chaves Signal, mensagens e mídia ficam no disco do usuário. A análise exige proteção dos dados locais.
A biblioteca usa SQLite via Diesel e oferece `SqliteDatabaseConfig::with_connection_init`, executado em cada conexão do pool.

## Decisão

1. **`protocol.db`** (store da biblioteca) e **`app.db`** (conversas, mensagens, índices FTS5) são cifrados com **SQLCipher 4.x**,
   via `libsqlite3-sys` com `bundled-sqlcipher-vendored-openssl`. O `bundled-sqlite` da biblioteca fica desligado, e os dois bancos
   compartilham o mesmo `libsqlite3-sys`, porque as features se unificam.
2. **Chave mestra:** 32 bytes aleatórios, usada como chave bruta (`PRAGMA key = "x'…'"`, sem PBKDF2) e selada com
   **DPAPI** (`CryptProtectData`, usuário atual).
3. O bloqueio do app (senha com Argon2id ou Windows Hello) pode envolver a chave numa segunda camada (Fase 11).
4. **A chave é validada numa conexão avulsa antes de criar o pool.** Com o r2d2, uma chave errada levaria ~25 s para falhar.
5. **Logs do SQLCipher silenciados ou redirecionados** (`PRAGMA cipher_log_level`), porque por padrão ele escreve direto no stderr.
6. A mídia em disco é cifrada com XChaCha20-Poly1305, usando chaves derivadas da chave mestra.
7. No logout ou na desvinculação remota, a chave e os arquivos são apagados.

## Alternativas consideradas

- **Backend de armazenamento próprio:** desnecessário, porque o gancho da biblioteca resolve.
- **SQLite3MultipleCiphers (sem OpenSSL):** evita Perl e o build do OpenSSL, mas é menos auditado que o SQLCipher padrão. Fica como plano B.
- **Banco sem cifra, confiando só no BitLocker:** não protege contra outro processo do mesmo usuário nem contra cópia do perfil. Rejeitada.

## Consequências

- Medido no S4: abertura inicial com migrações em 62 ms, reabertura em 12,6 ms, escrita +22 %. Chave errada e ausência de chave são recusadas.
  Nenhum texto em claro aparece nos arquivos, com controle positivo confirmando a varredura.
- (−) O build do OpenSSL leva ~30 min, por isso exige cache no CI (ADR 0008).
