//! Eventos (Fase 14b, C18): o convite (nome, quando, onde, link) e o segredo que decifra as respostas; e as
//! respostas, uma por pessoa (a mais recente vence): vou, talvez ou não vou.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Binary, Integer, Nullable, Text};
use ponte_core_domain::chat::EventRecord;
use serde::{Deserialize, Serialize};

use crate::R;

pub(crate) fn apply_event(c: &mut SqliteConnection, e: &EventRecord) -> R<()> {
    // O convite pode ser editado (outro nome, outra hora, cancelado): o mais recente vence; o segredo nunca
    // é trocado por um vazio.
    diesel::sql_query(
        "INSERT INTO events (chat, id, creator, name, description, start_ms, end_ms, location, join_link, canceled,
                             secret, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT (chat, id) DO UPDATE SET creator = excluded.creator, name = excluded.name,
             description = excluded.description, start_ms = excluded.start_ms, end_ms = excluded.end_ms,
             location = excluded.location, join_link = excluded.join_link, canceled = excluded.canceled,
             secret = CASE WHEN length(excluded.secret) > 0 THEN excluded.secret ELSE secret END, at = excluded.at
         WHERE excluded.at > at OR (excluded.at = at AND (excluded.canceled, excluded.name) > (canceled, name))",
    )
    .bind::<Text, _>(&e.chat)
    .bind::<Text, _>(&e.id)
    .bind::<Text, _>(&e.creator)
    .bind::<Text, _>(&e.name)
    .bind::<Nullable<Text>, _>(e.description.as_deref())
    .bind::<BigInt, _>(e.start_ms)
    .bind::<Nullable<BigInt>, _>(e.end_ms)
    .bind::<Nullable<Text>, _>(e.location.as_deref())
    .bind::<Nullable<Text>, _>(e.join_link.as_deref())
    .bind::<Integer, _>(i32::from(e.canceled))
    .bind::<Binary, _>(&e.secret)
    .bind::<BigInt, _>(e.at_ms)
    .execute(c)?;
    Ok(())
}

pub(crate) fn apply_response(
    c: &mut SqliteConnection,
    chat: &str,
    event_id: &str,
    responder: &str,
    response: &str,
    at_ms: i64,
) -> R<()> {
    diesel::sql_query(
        "INSERT INTO event_responses (chat, event_id, responder, response, at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (chat, event_id, responder) DO UPDATE SET response = excluded.response, at = excluded.at
         WHERE excluded.at > at OR (excluded.at = at AND excluded.response > response)",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(event_id)
    .bind::<Text, _>(responder)
    .bind::<Text, _>(response)
    .bind::<BigInt, _>(at_ms)
    .execute(c)?;
    Ok(())
}

/// O que o motor precisa para decifrar ou mandar uma resposta: quem criou e o segredo.
pub fn event_secret(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
) -> R<Option<(String, Vec<u8>)>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        creator: String,
        #[diesel(sql_type = Binary)]
        secret: Vec<u8>,
    }
    let r: Option<Row> =
        diesel::sql_query("SELECT creator, secret FROM events WHERE chat = ? AND id = ?")
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .get_result(c)
            .optional()?;
    Ok(r.filter(|r| !r.secret.is_empty())
        .map(|r| (r.creator, r.secret)))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EventView {
    pub name: String,
    pub description: Option<String>,
    /// Começo e fim (ms; o fim é opcional).
    pub start_ms: f64,
    pub end_ms: Option<f64>,
    pub location: Option<String>,
    pub join_link: Option<String>,
    pub canceled: bool,
    /// Quem vai e quem talvez vá (nomes); quantos não vão.
    pub going: Vec<String>,
    pub maybe: Vec<String>,
    pub not_going: u32,
    /// A resposta desta conta: "going", "maybe", "not_going" ou `None`.
    pub mine: Option<String>,
}

/// O evento com as respostas, para a bolha.
pub fn event_view(c: &mut SqliteConnection, chat: &str, id: &str) -> R<Option<EventView>> {
    #[derive(QueryableByName)]
    struct E {
        #[diesel(sql_type = Text)]
        name: String,
        #[diesel(sql_type = Nullable<Text>)]
        description: Option<String>,
        #[diesel(sql_type = BigInt)]
        start_ms: i64,
        #[diesel(sql_type = Nullable<BigInt>)]
        end_ms: Option<i64>,
        #[diesel(sql_type = Nullable<Text>)]
        location: Option<String>,
        #[diesel(sql_type = Nullable<Text>)]
        join_link: Option<String>,
        #[diesel(sql_type = Integer)]
        canceled: i32,
    }
    #[derive(QueryableByName)]
    struct Rs {
        #[diesel(sql_type = Text)]
        responder: String,
        #[diesel(sql_type = Text)]
        response: String,
    }
    let Some(e): Option<E> = diesel::sql_query(
        "SELECT name, description, start_ms, end_ms, location, join_link, canceled FROM events
         WHERE chat = ? AND id = ?",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .get_result(c)
    .optional()?
    else {
        return Ok(None);
    };
    let rs: Vec<Rs> = diesel::sql_query(
        "SELECT responder, response FROM event_responses WHERE chat = ? AND event_id = ? ORDER BY at, responder",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .load(c)?;
    let mut v = EventView {
        name: e.name,
        description: e.description,
        start_ms: e.start_ms as f64,
        end_ms: e.end_ms.map(|t| t as f64),
        location: e.location,
        join_link: e.join_link,
        canceled: e.canceled != 0,
        going: vec![],
        maybe: vec![],
        not_going: 0,
        mine: None,
    };
    for r in rs {
        let name = if r.responder == "me" {
            v.mine = Some(r.response.clone()).filter(|x| !x.is_empty());
            ponte_core_domain::lang::pick("Você", "You").to_owned()
        } else {
            crate::person_name(c, &r.responder)
        };
        match r.response.as_str() {
            "going" => v.going.push(name),
            "maybe" => v.maybe.push(name),
            "not_going" => v.not_going += 1,
            _ => {}
        }
    }
    Ok(Some(v))
}
