//! Blocos de histórico guardados antes do recibo ao celular (Fase 14b). O celular não reenvia um bloco já
//! confirmado; se o app cair entre receber e aplicar, o bloco fica aqui (no banco cifrado) e é aplicado na próxima
//! conexão. Aplicado, sai. Chave: o resumo SHA-256 do bloco comprimido (o mesmo bloco repetido não duplica).

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Binary, Text};

use crate::R;

/// Guarda o bloco comprimido, como veio do celular.
pub fn keep_history_chunk(c: &mut SqliteConnection, key: &str, data: &[u8], now_ms: i64) -> R<()> {
    diesel::sql_query("INSERT OR IGNORE INTO history_inbox (key, data, at) VALUES (?, ?, ?)")
        .bind::<Text, _>(key)
        .bind::<Binary, _>(data)
        .bind::<BigInt, _>(now_ms)
        .execute(c)?;
    Ok(())
}

/// O bloco foi aplicado (ou é ilegível): sai da caixa.
pub fn drop_history_chunk(c: &mut SqliteConnection, key: &str) -> R<()> {
    diesel::sql_query("DELETE FROM history_inbox WHERE key = ?")
        .bind::<Text, _>(key)
        .execute(c)?;
    Ok(())
}

/// Blocos ainda não aplicados, do mais antigo ao mais novo.
pub fn kept_history_chunks(c: &mut SqliteConnection, limit: i64) -> R<Vec<(String, Vec<u8>)>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        key: String,
        #[diesel(sql_type = Binary)]
        data: Vec<u8>,
    }
    let rows: Vec<Row> =
        diesel::sql_query("SELECT key, data FROM history_inbox ORDER BY at, key LIMIT ?")
            .bind::<BigInt, _>(limit)
            .load(c)?;
    Ok(rows.into_iter().map(|r| (r.key, r.data)).collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn kept_until_dropped_and_not_duplicated() {
        let mut c = SqliteConnection::establish(":memory:").unwrap();
        ponte_store::run_migrations(&mut c).unwrap();
        keep_history_chunk(&mut c, "a", b"um", 2).unwrap();
        keep_history_chunk(&mut c, "b", b"dois", 1).unwrap();
        keep_history_chunk(&mut c, "a", b"um", 3).unwrap();
        let kept = kept_history_chunks(&mut c, 10).unwrap();
        assert_eq!(
            kept,
            vec![
                ("b".to_owned(), b"dois".to_vec()),
                ("a".to_owned(), b"um".to_vec())
            ]
        );
        drop_history_chunk(&mut c, "b").unwrap();
        assert_eq!(kept_history_chunks(&mut c, 10).unwrap().len(), 1);
    }
}
