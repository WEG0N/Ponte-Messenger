//! Histórico de chamadas (Fase 10, J08): cada chamada é um registro atualizado ao longo dela (tocando → atendida →
//! duração final); a versão de `at_ms` maior vence, e no empate a mais "final".

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use ponte_core_domain::call::{CallOutcome, CallRecord};
use serde::{Deserialize, Serialize};

use crate::R;

use crate::cached::fixed;

pub(crate) fn apply_call(c: &mut SqliteConnection, r: &CallRecord) -> R<()> {
    diesel::sql_query(
        "INSERT INTO calls (id, peer, from_me, video, grp, started_ms, duration, outcome, outcome_rank, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (id) DO UPDATE SET peer = excluded.peer, from_me = excluded.from_me, video = excluded.video,
             grp = excluded.grp, started_ms = excluded.started_ms, duration = excluded.duration,
             outcome = excluded.outcome, outcome_rank = excluded.outcome_rank, at = excluded.at
         WHERE excluded.at > at
            OR (excluded.at = at AND (excluded.outcome_rank > outcome_rank
                OR (excluded.outcome_rank = outcome_rank AND excluded.duration > duration)))",
    )
    .bind::<Text, _>(&r.id)
    .bind::<Text, _>(&r.peer)
    .bind::<Integer, _>(i32::from(r.from_me))
    .bind::<Integer, _>(i32::from(r.video))
    .bind::<Nullable<Text>, _>(r.group.as_deref())
    .bind::<BigInt, _>(r.started_ms)
    .bind::<Integer, _>(i32::try_from(r.duration_secs).unwrap_or(i32::MAX))
    .bind::<Text, _>(r.outcome.as_str())
    .bind::<Integer, _>(r.outcome.rank())
    .bind::<BigInt, _>(r.at_ms)
    .execute(c)?;
    Ok(())
}

/// Chamada como o histórico mostra.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CallView {
    pub id: String,
    pub peer: String,
    pub name: String,
    pub from_me: bool,
    pub video: bool,
    pub group: Option<String>,
    pub started_ms: f64,
    pub duration_secs: u32,
    pub outcome: CallOutcome,
}

/// Histórico de chamadas, a mais recente primeiro (J08).
pub fn list_calls(c: &mut SqliteConnection, limit: u32) -> R<Vec<CallView>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = Text)]
        peer: String,
        #[diesel(sql_type = Integer)]
        from_me: i32,
        #[diesel(sql_type = Integer)]
        video: i32,
        #[diesel(sql_type = Nullable<Text>)]
        grp: Option<String>,
        #[diesel(sql_type = BigInt)]
        started_ms: i64,
        #[diesel(sql_type = Integer)]
        duration: i32,
        #[diesel(sql_type = Text)]
        outcome: String,
    }
    let rows: Vec<Row> = fixed(
        "SELECT id, peer, from_me, video, grp, started_ms, duration, outcome FROM calls
         ORDER BY started_ms DESC, id LIMIT ?",
    )
    .bind::<BigInt, _>(i64::from(limit.min(1_000)))
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| CallView {
            name: crate::groups::person_name(c, &r.peer),
            id: r.id,
            peer: r.peer,
            from_me: r.from_me == 1,
            video: r.video == 1,
            group: r.grp,
            started_ms: r.started_ms as f64,
            duration_secs: u32::try_from(r.duration).unwrap_or(0),
            outcome: CallOutcome::parse(&r.outcome),
        })
        .collect())
}
