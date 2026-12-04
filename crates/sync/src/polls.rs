//! Enquetes (Fase 14b, C17): a pergunta, as opções e o segredo que decifra os votos; e os votos, um por pessoa (o mais
//! recente vence). O resultado conta os votos por opção e diz quem votou em quê.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Binary, Integer, Text};
use serde::{Deserialize, Serialize};

use crate::R;

use crate::cached::fixed;

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_poll(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    creator: &str,
    question: &str,
    options: &[String],
    selectable: u32,
    secret: &[u8],
) -> R<()> {
    let opts = serde_json::to_string(options).unwrap_or_else(|_| "[]".into());
    diesel::sql_query(
        "INSERT INTO polls (chat, id, creator, question, options, selectable, secret) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (chat, id) DO UPDATE SET creator = excluded.creator, question = excluded.question,
             options = excluded.options, selectable = excluded.selectable,
             secret = CASE WHEN length(excluded.secret) > 0 THEN excluded.secret ELSE secret END",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<Text, _>(creator)
    .bind::<Text, _>(question)
    .bind::<Text, _>(opts)
    .bind::<Integer, _>(i32::try_from(selectable).unwrap_or(1))
    .bind::<Binary, _>(secret)
    .execute(c)?;
    Ok(())
}

pub(crate) fn apply_vote(
    c: &mut SqliteConnection,
    chat: &str,
    poll_id: &str,
    voter: &str,
    options: &[String],
    at_ms: i64,
) -> R<()> {
    let opts = serde_json::to_string(options).unwrap_or_else(|_| "[]".into());
    diesel::sql_query(
        "INSERT INTO poll_votes (chat, poll_id, voter, options, at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (chat, poll_id, voter) DO UPDATE SET options = excluded.options, at = excluded.at
         WHERE excluded.at > at OR (excluded.at = at AND excluded.options > options)",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(poll_id)
    .bind::<Text, _>(voter)
    .bind::<Text, _>(opts)
    .bind::<BigInt, _>(at_ms)
    .execute(c)?;
    Ok(())
}

/// Quem criou a enquete, as opções e o segredo.
pub type PollKey = (String, Vec<String>, Vec<u8>);

/// O que o motor precisa para decifrar um voto: quem criou, as opções e o segredo.
pub fn poll_secret(c: &mut SqliteConnection, chat: &str, id: &str) -> R<Option<PollKey>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        creator: String,
        #[diesel(sql_type = Text)]
        options: String,
        #[diesel(sql_type = Binary)]
        secret: Vec<u8>,
    }
    let r: Option<Row> =
        fixed("SELECT creator, options, secret FROM polls WHERE chat = ? AND id = ?")
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .get_result(c)
            .optional()?;
    Ok(r.filter(|r| !r.secret.is_empty()).map(|r| {
        let opts: Vec<String> = serde_json::from_str(&r.options).unwrap_or_default();
        (r.creator, opts, r.secret)
    }))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollVoterView {
    pub jid: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollOptionView {
    pub name: String,
    pub voters: Vec<PollVoterView>,
    /// Esta conta escolheu esta opção.
    pub mine: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollView {
    pub question: String,
    pub selectable: u32,
    pub options: Vec<PollOptionView>,
    /// Quantas pessoas votaram.
    pub voters: u32,
}

/// A enquete com o resultado, para a bolha.
pub fn poll_view(c: &mut SqliteConnection, chat: &str, id: &str) -> R<Option<PollView>> {
    #[derive(QueryableByName)]
    struct P {
        #[diesel(sql_type = Text)]
        question: String,
        #[diesel(sql_type = Text)]
        options: String,
        #[diesel(sql_type = Integer)]
        selectable: i32,
    }
    #[derive(QueryableByName)]
    struct V {
        #[diesel(sql_type = Text)]
        voter: String,
        #[diesel(sql_type = Text)]
        options: String,
    }
    let Some(p): Option<P> =
        fixed("SELECT question, options, selectable FROM polls WHERE chat = ? AND id = ?")
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .get_result(c)
            .optional()?
    else {
        return Ok(None);
    };
    let names: Vec<String> = serde_json::from_str(&p.options).unwrap_or_default();
    let votes: Vec<V> = fixed(
        "SELECT voter, options FROM poll_votes WHERE chat = ? AND poll_id = ? ORDER BY at, voter",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .load(c)?;
    let mut options: Vec<PollOptionView> = names
        .iter()
        .map(|n| PollOptionView {
            name: n.clone(),
            voters: vec![],
            mine: false,
        })
        .collect();
    let mut voters = 0;
    for v in votes {
        let chosen: Vec<String> = serde_json::from_str(&v.options).unwrap_or_default();
        if chosen.is_empty() {
            continue;
        }
        voters += 1;
        let name = if v.voter == "me" {
            ponte_core_domain::lang::pick("Você", "You").to_owned()
        } else {
            crate::person_name(c, &v.voter)
        };
        for o in options.iter_mut().filter(|o| chosen.contains(&o.name)) {
            if v.voter == "me" {
                o.mine = true;
            }
            o.voters.push(PollVoterView {
                jid: v.voter.clone(),
                name: name.clone(),
            });
        }
    }
    Ok(Some(PollView {
        question: p.question,
        selectable: u32::try_from(p.selectable).unwrap_or(1),
        options,
        voters,
    }))
}
