//! Consultas de texto fixo que o diesel guarda preparadas na conexão.
//!
//! O diesel nunca guarda as consultas de [`diesel::sql_query`] (o texto poderia ser montado na hora, e o cache cresceria
//! sem limite), então cada uma era compilada de novo pelo SQLite a cada fato, gatilhos incluídos: na sincronização
//! inicial, centenas de milhares de vezes. [`fixed`] faz o mesmo que `sql_query`, mas só aceita texto `&'static str`
//! (um literal no código), e aí a consulta pode ficar guardada: o cache fica do tamanho do número de textos fixos.
//!
//! Os parâmetros são só `?` (sem número, como `?1`), um por `.bind`, na ordem do texto; o texto não pode ter `?`
//! fora dos parâmetros (dentro de aspas, por exemplo).

use std::marker::PhantomData;

use diesel::QueryResult;
use diesel::query_builder::{AstPass, Query, QueryFragment, QueryId};
use diesel::query_dsl::RunQueryDslSupport;
use diesel::serialize::ToSql;
use diesel::sql_types::{HasSqlType, Untyped};
use diesel::sqlite::Sqlite;

/// Uma consulta de texto fixo (ver o módulo). Os parâmetros entram com `.bind`, como em `sql_query`.
#[derive(Debug, Clone, Copy)]
#[must_use = "a consulta só roda com execute, load ou get_result"]
pub(crate) struct Fixed(&'static str);

/// Como `diesel::sql_query`, para texto fixo; a consulta fica preparada na conexão.
pub(crate) fn fixed(sql: &'static str) -> Fixed {
    Fixed(sql)
}

/// Uma consulta fixa com mais um parâmetro.
#[must_use = "a consulta só roda com execute, load ou get_result"]
pub(crate) struct Bound<Q, V, ST> {
    inner: Q,
    value: V,
    /// Posição deste parâmetro (1 = o primeiro).
    n: usize,
    st: PhantomData<ST>,
}

/// O texto da consulta.
pub(crate) trait Piece {
    fn sql(&self) -> &'static str;
}

impl Piece for Fixed {
    fn sql(&self) -> &'static str {
        self.0
    }
}

impl<Q: Piece, V, ST> Piece for Bound<Q, V, ST> {
    fn sql(&self) -> &'static str {
        self.inner.sql()
    }
}

impl Fixed {
    pub(crate) fn bind<ST, V>(self, value: V) -> Bound<Self, V, ST> {
        Bound {
            inner: self,
            value,
            n: 1,
            st: PhantomData,
        }
    }
}

impl<Q: Piece, V, ST> Bound<Q, V, ST> {
    pub(crate) fn bind<ST2, V2>(self, value: V2) -> Bound<Self, V2, ST2> {
        let n = self.n + 1;
        Bound {
            inner: self,
            value,
            n,
            st: PhantomData,
        }
    }
}

/// O trecho `i` do texto (entre o parâmetro `i` e o seguinte).
fn part(sql: &'static str, i: usize) -> QueryResult<&'static str> {
    sql.split('?').nth(i).ok_or_else(|| {
        diesel::result::Error::QueryBuilderError("mais parâmetros que `?` na consulta fixa".into())
    })
}

impl QueryFragment<Sqlite> for Fixed {
    fn walk_ast<'b>(&'b self, mut out: AstPass<'_, 'b, Sqlite>) -> QueryResult<()> {
        // Diferente de `sql_query`, não marca a consulta como "não guardar": o texto nunca muda.
        out.push_sql(part(self.0, 0)?);
        Ok(())
    }
}

impl<Q, V, ST> QueryFragment<Sqlite> for Bound<Q, V, ST>
where
    Q: QueryFragment<Sqlite> + Piece,
    V: ToSql<ST, Sqlite>,
    Sqlite: HasSqlType<ST>,
{
    fn walk_ast<'b>(&'b self, mut out: AstPass<'_, 'b, Sqlite>) -> QueryResult<()> {
        self.inner.walk_ast(out.reborrow())?;
        out.push_bind_param::<ST, V>(&self.value)?;
        out.push_sql(part(self.sql(), self.n)?);
        Ok(())
    }
}

impl QueryId for Fixed {
    type QueryId = ();
    const HAS_STATIC_QUERY_ID: bool = false;
}

impl<Q, V, ST> QueryId for Bound<Q, V, ST> {
    type QueryId = ();
    const HAS_STATIC_QUERY_ID: bool = false;
}

impl Query for Fixed {
    type SqlType = Untyped;
}

impl<Q, V, ST> Query for Bound<Q, V, ST> {
    type SqlType = Untyped;
}

impl RunQueryDslSupport for Fixed {}
impl<Q, V, ST> RunQueryDslSupport for Bound<Q, V, ST> {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_keeps_its_parameters_in_order() {
        let q = fixed("SELECT ? AS a, ? AS b")
            .bind::<diesel::sql_types::Text, _>("x")
            .bind::<diesel::sql_types::Integer, _>(2);
        let sql = diesel::debug_query::<Sqlite, _>(&q).to_string();
        assert!(sql.starts_with("SELECT ? AS a, ? AS b"), "{sql}");
        assert_eq!(q.n, 2);
    }
}
