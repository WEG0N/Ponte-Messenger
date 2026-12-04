//! Banco novo e rápido para os testes de propriedade: as migrações rodam uma vez num banco modelo; cada caso recria
//! o esquema final (tabelas, índices, gatilhos e a busca FTS5) a partir do texto guardado no `sqlite_master`, numa
//! transação só, em vez de reaplicar as mais de 30 migrações milhares de vezes.

#![allow(clippy::unwrap_used, dead_code)]

use std::sync::OnceLock;

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::sql_types::Text;
use diesel::{Connection, SqliteConnection};

fn schema() -> &'static str {
    static SCHEMA: OnceLock<String> = OnceLock::new();
    SCHEMA.get_or_init(|| {
        #[derive(QueryableByName)]
        struct S {
            #[diesel(sql_type = Text)]
            name: String,
            #[diesel(sql_type = Text)]
            sql: String,
        }
        let mut c = SqliteConnection::establish(":memory:").unwrap();
        ponte_store::run_migrations(&mut c).unwrap();
        let rows: Vec<S> = diesel::sql_query(
            "SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY rowid",
        )
        .load(&mut c)
        .unwrap();
        // As tabelas internas da busca (FTS5) nascem com a tabela virtual; recriá-las à mão daria conflito.
        let virtuals: Vec<String> = rows
            .iter()
            .filter(|r| r.sql.to_uppercase().starts_with("CREATE VIRTUAL TABLE"))
            .map(|r| format!("{}_", r.name))
            .collect();
        let mut out = String::from("BEGIN;\n");
        for r in rows {
            // Idem para as internas do SQLite (`sqlite_sequence`, criada pelo AUTOINCREMENT).
            if r.name.starts_with("sqlite_")
                || virtuals.iter().any(|v| r.name.starts_with(v.as_str()))
            {
                continue;
            }
            out.push_str(&r.sql);
            out.push_str(";\n");
        }
        out.push_str("COMMIT;\n");
        out
    })
}

/// Banco em memória com o esquema atual, pronto para `apply`.
pub fn fresh_db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    c.batch_execute(schema()).unwrap();
    c
}
