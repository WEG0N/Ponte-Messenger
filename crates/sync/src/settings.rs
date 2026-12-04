//! Preferências da conta guardadas no banco local (Fase 11): o temporizador padrão e as prévias de link. Ficam na
//! tabela `meta`, com o prefixo `conta.`, e somem com a conta (o banco é apagado ao desconectar).

use diesel::prelude::*;
use diesel::sql_types::Text;

use crate::R;

use crate::cached::fixed;

fn key_of(key: &str) -> String {
    format!("conta.{key}")
}

/// O valor guardado, se houver.
pub fn account_setting(c: &mut SqliteConnection, key: &str) -> R<Option<String>> {
    #[derive(QueryableByName)]
    struct V {
        #[diesel(sql_type = Text)]
        value: String,
    }
    let v: Option<V> = fixed("SELECT value FROM meta WHERE key = ?")
        .bind::<Text, _>(key_of(key))
        .get_result(c)
        .optional()?;
    Ok(v.map(|v| v.value))
}

/// Guarda (ou troca) o valor.
pub fn set_account_setting(c: &mut SqliteConnection, key: &str, value: &str) -> R<()> {
    diesel::sql_query(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
    )
    .bind::<Text, _>(key_of(key))
    .bind::<Text, _>(value)
    .execute(c)?;
    Ok(())
}
