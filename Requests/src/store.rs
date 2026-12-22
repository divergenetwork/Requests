//! What is kept, in the tool's database: the outgoing requests, the
//! answers nobody was waiting for, and where the indices have got to.
//!
//! The proxy beside the program serves it Postgres on the loopback, in
//! three scopes. One is used here: **`Instance`**, this Requests'
//! alone, which goes with the agent or the tool it is of.
//!
//! The rules:
//!
//! 1. **An index is drawn here, and never twice.** A request is known
//!    by a number that counts up from 0, from a sequence in the
//!    database: a container that starts again goes on from where the
//!    last one stopped, so an index an agent still holds never comes
//!    to name another request.
//! 2. **An outgoing request is kept until it is answered, retracted
//!    or ended for good**, with all it takes to make it again: what
//!    was asked, of whom, whether it takes an answer, and for which
//!    agent. **An answer nobody was waiting for is kept until it is
//!    read.** See [`requests`](crate::requests).
//! 3. **An answer is read once.** Reading it removes it, in the one
//!    statement that reads it: of two that read at once, one has it.

use chrono::{DateTime, Utc};
use diverge_sdk::container_proxy::inside::{Client, Scope};
use diverge_sdk::daemon::creator::Creator;
use diverge_sdk::daemon::endpoints::requests::create::client::request::To;
use rmcp::model::ContentBlock;
use sqlx::postgres::{PgPoolOptions, PgRow};
use sqlx::types::Json;
use sqlx::{PgPool, Row as _};
use tokio::sync::OnceCell;

use crate::ask::Asker;

/// How many times making the tables is tried.
const ENSURED: u32 = 3;

/// Where the indices have got to: rule 1.
pub const INDICES: &str = "create sequence if not exists request_indices minvalue 0 start with 0";

/// The answers nobody was waiting for, each by its request's index:
/// rules 2 and 3.
pub const RESPONSES: &str = r#"create table if not exists responses ("index" bigint primary key, request text not null, asked timestamptz not null, response jsonb not null, answered_by jsonb not null, answered timestamptz not null)"#;

/// The outgoing requests, each by its index, with all it takes to make
/// it again: rule 2.
pub const OUTGOING: &str = r#"create table if not exists outgoing ("index" bigint primary key, request text not null, "to" jsonb not null, respondable bool not null, asker jsonb, asked timestamptz not null)"#;

/// A request that is outgoing: all it takes to make it again.
#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    /// The request's index.
    pub index: u64,
    /// What was asked.
    pub request: String,
    /// Whom it was made of.
    pub to: To,
    /// Whether it takes an answer.
    pub respondable: bool,
    /// The agent that made it, where an agent did.
    pub asker: Option<Asker>,
    /// When it was asked.
    pub asked: DateTime<Utc>,
}

/// A request that was answered: what was asked, and the answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Answered {
    /// The request's index.
    pub index: u64,
    /// What was asked.
    pub request: String,
    /// When it was asked.
    pub asked: DateTime<Utc>,
    /// The answer: its content, in order, as the one who answered
    /// wrote it.
    pub response: Vec<ContentBlock>,
    /// Who answered.
    pub from: Creator,
    /// When the answer came.
    pub answered: DateTime<Utc>,
}

/// What a database's failure says.
pub fn failed(error: sqlx::Error) -> String {
    format!("the database could not be used: {error}")
}

/// The pool, made and its tables ensured on first use. A failure
/// leaves nothing behind, so the next use tries again.
#[derive(Default)]
pub struct Store {
    /// Where the database is, where it is not the proxy's.
    at: Option<String>,
    instance: OnceCell<PgPool>,
}

impl Store {
    /// A store on the database at `url`, and not on the proxy's.
    #[cfg(test)]
    pub fn at(url: String) -> Store {
        Store { at: Some(url), instance: OnceCell::new() }
    }

    /// This instance's database.
    pub async fn instance(&self, client: &Client) -> Result<&PgPool, String> {
        self.instance
            .get_or_try_init(|| async {
                let url = self.at.clone().unwrap_or_else(|| client.postgres_url(Scope::Instance));
                let pool = PgPoolOptions::new().max_connections(4).connect(&url).await?;
                let mut attempt = 1;
                loop {
                    let ensured = async {
                        for statement in [INDICES, RESPONSES, OUTGOING] {
                            sqlx::query(statement).execute(&pool).await?;
                        }
                        Ok::<_, sqlx::Error>(())
                    };
                    match ensured.await {
                        Ok(()) => break,
                        Err(error) if attempt == ENSURED => return Err(error),
                        Err(_) => attempt += 1,
                    }
                }
                Ok(pool)
            })
            .await
            .map_err(failed)
    }
}

/// The next index: rule 1.
pub async fn next(instance: &PgPool) -> Result<u64, String> {
    let index: i64 = sqlx::query("select nextval('request_indices')").fetch_one(instance).await.map_err(failed)?.try_get(0).map_err(failed)?;
    u64::try_from(index).map_err(|_| "the database counts indices from below 0".to_string())
}

/// Keep an answer: rule 2. One that is kept already is left as it is.
pub async fn keep(instance: &PgPool, answered: &Answered) -> Result<(), String> {
    let index = i64::try_from(answered.index).map_err(|_| "the index is too large to keep".to_string())?;
    sqlx::query(r#"insert into responses ("index", request, asked, response, answered_by, answered) values ($1, $2, $3, $4, $5, $6) on conflict ("index") do nothing"#)
        .bind(index)
        .bind(&answered.request)
        .bind(answered.asked)
        .bind(Json(&answered.response))
        .bind(Json(&answered.from))
        .bind(answered.answered)
        .execute(instance)
        .await
        .map_err(failed)?;
    Ok(())
}

/// Keep an outgoing request: rule 2. One that is kept already is left
/// as it is.
pub async fn remember(instance: &PgPool, outgoing: &Outgoing) -> Result<(), String> {
    let index = i64::try_from(outgoing.index).map_err(|_| "the index is too large to keep".to_string())?;
    sqlx::query(r#"insert into outgoing ("index", request, "to", respondable, asker, asked) values ($1, $2, $3, $4, $5, $6) on conflict ("index") do nothing"#)
        .bind(index)
        .bind(&outgoing.request)
        .bind(Json(&outgoing.to))
        .bind(outgoing.respondable)
        .bind(outgoing.asker.as_ref().map(Json))
        .bind(outgoing.asked)
        .execute(instance)
        .await
        .map_err(failed)?;
    Ok(())
}

/// Keep the outgoing request `index` no longer: it was answered,
/// retracted or ended for good. Rule 2.
pub async fn forget(instance: &PgPool, index: u64) -> Result<(), String> {
    let Ok(index) = i64::try_from(index) else { return Ok(()) };
    sqlx::query(r#"delete from outgoing where "index" = $1"#).bind(index).execute(instance).await.map_err(failed)?;
    Ok(())
}

/// Every outgoing request kept, by index: rule 2.
pub async fn outgoing(instance: &PgPool) -> Result<Vec<Outgoing>, String> {
    let rows = sqlx::query(r#"select "index", request, "to", respondable, asker, asked from outgoing order by "index""#).fetch_all(instance).await.map_err(failed)?;
    rows.iter()
        .map(|row| {
            let index: i64 = row.try_get("index").map_err(failed)?;
            let Json(to): Json<To> = row.try_get("to").map_err(failed)?;
            let asker: Option<Json<Asker>> = row.try_get("asker").map_err(failed)?;
            Ok(Outgoing {
                index: u64::try_from(index).map_err(|_| "an outgoing request is kept under an index below 0".to_string())?,
                request: row.try_get("request").map_err(failed)?,
                to,
                respondable: row.try_get("respondable").map_err(failed)?,
                asker: asker.map(|Json(asker)| asker),
                asked: row.try_get("asked").map_err(failed)?,
            })
        })
        .collect()
}

/// A row, read as the answer it is.
fn read(row: &PgRow) -> Result<Answered, String> {
    let index: i64 = row.try_get("index").map_err(failed)?;
    let Json(response): Json<Vec<ContentBlock>> = row.try_get("response").map_err(failed)?;
    let Json(from): Json<Creator> = row.try_get("answered_by").map_err(failed)?;
    Ok(Answered {
        index: u64::try_from(index).map_err(|_| "an answer is kept under an index below 0".to_string())?,
        request: row.try_get("request").map_err(failed)?,
        asked: row.try_get("asked").map_err(failed)?,
        response,
        from,
        answered: row.try_get("answered").map_err(failed)?,
    })
}

/// Every answer kept, by index.
pub async fn unread(instance: &PgPool) -> Result<Vec<Answered>, String> {
    let rows = sqlx::query(r#"select "index", request, asked, response, answered_by, answered from responses order by "index""#).fetch_all(instance).await.map_err(failed)?;
    rows.iter().map(read).collect()
}

/// Read the answer kept for `index`, where there is one, and keep it
/// no longer: rule 3.
pub async fn take(instance: &PgPool, index: u64) -> Result<Option<Answered>, String> {
    let Ok(index) = i64::try_from(index) else { return Ok(None) };
    let row = sqlx::query(r#"delete from responses where "index" = $1 returning "index", request, asked, response, answered_by, answered"#).bind(index).fetch_optional(instance).await.map_err(failed)?;
    row.as_ref().map(read).transpose()
}

/// A database of its own for a test, on the server
/// `REQUESTS_TEST_POSTGRES` names: the URL of one whose `postgres`
/// database may be used to make others, as
/// `postgres://user@127.0.0.1:5432`. Without it, nothing: the test
/// that asks tests nothing.
#[cfg(test)]
pub async fn fresh(what: &str) -> Option<String> {
    let url = std::env::var("REQUESTS_TEST_POSTGRES").ok()?;
    let admin = PgPool::connect(&format!("{url}/postgres")).await.expect("the server");
    let name = format!("requests_{what}_{}", std::process::id());
    sqlx::query(sqlx::AssertSqlSafe(format!("create database {name}"))).execute(&admin).await.expect("a database");
    Some(format!("{url}/{name}"))
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone as _;
    use serde_json::json;

    use super::*;

    fn answered(index: u64, text: &str) -> Answered {
        Answered {
            index,
            request: format!("question {index}"),
            asked: Utc.with_ymd_and_hms(2026, 12, 10, 9, 0, 0).single().expect("a time"),
            response: vec![ContentBlock::text(text), ContentBlock::text("and more")],
            from: serde_json::from_value(json!({ "type": "client", "identity": { "issuer": "https://identity.diverge.network", "subject": "ronald.alice" } })).expect("an account"),
            answered: Utc.with_ymd_and_hms(2026, 12, 10, 9, 5, 0).single().expect("a time"),
        }
    }

    /// Everything this asks of the database, against a real one: run
    /// with `REQUESTS_TEST_POSTGRES` set. Without it, nothing is
    /// tested here.
    #[test]
    fn indices_go_on_and_an_answer_is_kept_until_it_is_read() {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime").block_on(async {
            let Some(url) = fresh("store").await else { return };
            let client = Client::default();
            let store = Store::at(url.clone());
            let instance = store.instance(&client).await.expect("the database");
            // Rule 1: from 0, one at a time.
            assert_eq!((next(instance).await, next(instance).await, next(instance).await), (Ok(0), Ok(1), Ok(2)));
            // Rule 2: kept, and kept once.
            assert_eq!(unread(instance).await, Ok(Vec::new()));
            keep(instance, &answered(2, "yes")).await.expect("kept");
            keep(instance, &answered(0, "no")).await.expect("kept");
            keep(instance, &answered(2, "another answer")).await.expect("left as it is");
            assert_eq!(unread(instance).await, Ok(vec![answered(0, "no"), answered(2, "yes")]));
            // A container that starts again finds the answers, and goes on counting.
            let again = Store::at(url);
            let instance = again.instance(&client).await.expect("the database");
            assert_eq!(unread(instance).await.map(|kept| kept.len()), Ok(2));
            assert_eq!(next(instance).await, Ok(3));
            // Rule 3: read once.
            assert_eq!(take(instance, 2).await, Ok(Some(answered(2, "yes"))));
            assert_eq!(take(instance, 2).await, Ok(None));
            assert_eq!(take(instance, 7).await, Ok(None));
            assert_eq!(unread(instance).await, Ok(vec![answered(0, "no")]));
        });
    }

    fn outgoing_request(index: u64, respondable: bool, asker: Option<Asker>) -> Outgoing {
        Outgoing {
            index,
            request: format!("question {index}"),
            to: serde_json::from_value(json!({ "only": { "agent_tags": ["oncall"] } })).expect("a request's `to`"),
            respondable,
            asker,
            asked: Utc.with_ymd_and_hms(2026, 12, 10, 9, 0, 0).single().expect("a time"),
        }
    }

    /// Against a real database, as above.
    #[test]
    fn an_outgoing_request_is_kept_until_it_is_forgotten() {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime").block_on(async {
            let Some(url) = fresh("outgoing").await else { return };
            let client = Client::default();
            let store = Store::at(url.clone());
            let instance = store.instance(&client).await.expect("the database");
            let helper = Asker::Local(serde_json::from_value(json!({ "template": "9f2c", "index": 0 })).expect("an agent"));
            // Rule 2: kept, and kept once, with all it takes to make it again.
            assert_eq!(outgoing(instance).await, Ok(Vec::new()));
            remember(instance, &outgoing_request(1, false, None)).await.expect("kept");
            remember(instance, &outgoing_request(0, true, Some(helper.clone()))).await.expect("kept");
            remember(instance, &Outgoing { request: "another question".to_string(), ..outgoing_request(1, true, None) }).await.expect("left as it is");
            assert_eq!(outgoing(instance).await, Ok(vec![outgoing_request(0, true, Some(helper.clone())), outgoing_request(1, false, None)]));
            // A container that starts again finds them.
            let again = Store::at(url);
            let instance = again.instance(&client).await.expect("the database");
            assert_eq!(outgoing(instance).await.map(|kept| kept.len()), Ok(2));
            // Forgotten, it is kept no longer; forgetting it again is nothing.
            forget(instance, 0).await.expect("forgotten");
            forget(instance, 0).await.expect("forgotten");
            forget(instance, 7).await.expect("forgotten");
            assert_eq!(outgoing(instance).await, Ok(vec![outgoing_request(1, false, None)]));
            // An agent of another daemon's is kept as the account and the agent there.
            let remote: Asker = serde_json::from_value(json!({ "account": { "issuer": "https://identity.diverge.network", "subject": "ronald.daemon-b", "via": [{ "issuer": "https://identity.diverge.network", "subject": "ronald.alice" }] }, "agent": { "template": "9f2c", "index": 4 } })).expect("an agent of another daemon's");
            assert!(matches!(remote, Asker::Remote { .. }));
            remember(instance, &outgoing_request(2, true, Some(remote.clone()))).await.expect("kept");
            // And what an earlier version kept, an agent's key alone, reads as an agent of this daemon's.
            sqlx::query(r#"insert into outgoing ("index", request, "to", respondable, asker, asked) values (3, 'old', '"all"', true, '{"template":"9f2c","index":0}', now())"#).execute(instance).await.expect("kept as before");
            let kept = outgoing(instance).await.expect("the outgoing requests");
            assert_eq!(kept.iter().map(|kept| (kept.index, kept.asker.clone())).collect::<Vec<_>>(), [(1, None), (2, Some(remote)), (3, Some(helper))]);
        });
    }
}
