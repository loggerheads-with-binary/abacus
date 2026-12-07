//! The access log: one row per successful evaluation, plus a way to browse it and to run read-only SQL over it.
//!
//! Writes never slow evaluation down: `Log::record` hands the row to a background task that inserts in batches
//! (and drops rows, with a warning, if the queue ever fills up).
//!
//! Ad-hoc SQL is the sensitive part, so it is boxed in three ways, with nothing copied. (1) The query runs on the
//! real table but behind a CTE named `access_log` that holds only the rows the caller may read (their scope, newest
//! first, capped), so the name resolves to that slice. (2) Text that could reach the real table past the CTE
//! (a schema-qualified name such as `main.access_log`) is rejected before it runs. (3) The connection is
//! `query_only`, and an engine-level authorizer allows only SELECT, reads of that one table and a short list of
//! functions; a watchdog interrupts slow queries.

use crate::{AppState, api::R, auth::*, db, error::AppError};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::HeaderMap,
    routing::{get, post},
};
use chrono::{DateTime, SecondsFormat, Utc};
use libsql::{
    AuthAction, AuthContext, Authorization, Connection, Database, TransactionBehavior, Value,
    params,
};
use serde::Deserialize;
use serde_json::{Value as Json_, json};
use sha2::{Digest, Sha256};
use std::{sync::Arc, sync::OnceLock, time::Duration};
use tokio::sync::{Semaphore, mpsc};

/// Newest matching rows a SQL query can see.
const SCAN_CAP: i64 = 20_000;
/// Rows a SQL query may return.
const RESULT_CAP: usize = 1_000;
const QUERY_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_SQL_LEN: usize = 4_000;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/access-log", get(list))
        .route("/v1/access-log/query", post(query))
        .route("/v1/access-log/unknown-flags", get(unknown_flags))
        .route("/v1/analytics", get(stats))
        .route("/v1/analytics/keys", get(key_usage))
        .route("/v1/analytics/changes", get(change_activity))
}

// ---------- recording ----------

/// What to store of the caller-supplied `subject_id`, which may be personal data.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Subjects {
    /// A sha256 prefix: equal subjects still match, but the id itself is not stored. The default.
    Hash,
    Plain,
    Off,
}

impl Subjects {
    pub fn from_env(v: &str) -> Self {
        match v.trim().to_ascii_lowercase().as_str() {
            "plain" | "raw" => Self::Plain,
            "off" | "none" => Self::Off,
            _ => Self::Hash,
        }
    }
}

pub struct Entry {
    pub namespace: String,
    pub flag: String,
    pub env: String,
    pub event_id: Option<String>,
    pub subject: Option<String>,
    pub attempt: Option<i64>,
    pub variant: String,
    pub value: String,
    pub reason: String,
    pub version: i64,
    pub actor: String,
    /// api_keys.id of the calling key; None for dashboard users.
    pub key_id: Option<String>,
    pub outcome: &'static str,
    pub client: Client,
    /// Targeting attributes, normalized (see `eval::attributes`).
    pub country: Option<String>,
    pub region: Option<String>,
    pub plan: Option<String>,
}

/// Who is calling, as far as the request says.
#[derive(Clone, Default)]
pub struct Client {
    pub name: Option<String>,
    pub ip: String,
    pub tags: Vec<String>,
}

/// Caller-chosen label from the `X-Client-Name` header. Control characters are dropped and it is cut to 100 chars.
pub fn client_name(h: &HeaderMap) -> Option<String> {
    let v = h.get("x-client-name")?.to_str().ok()?;
    let v: String = v.chars().filter(|c| !c.is_control()).take(100).collect();
    let v = v.trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// `ABACUS_TRUSTED_PROXY_HOPS`: how many proxies we control sit in front of us. Default 0.
pub fn trusted_hops() -> usize {
    static HOPS: OnceLock<usize> = OnceLock::new();
    *HOPS.get_or_init(|| {
        std::env::var("ABACUS_TRUSTED_PROXY_HOPS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    })
}
/// Every `X-Forwarded-For` entry, left to right, across repeated header lines.
pub fn forwarded_for(h: &HeaderMap) -> Vec<String> {
    h.get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|p| p.trim().to_string())
        .collect()
}
/// The caller's address. With `ABACUS_TRUSTED_PROXY_HOPS=N` (N proxies we control sit in front) it is the Nth entry from the
/// right of `X-Forwarded-For`, the one our own proxy appended; clients cannot forge that. Default 0: the socket peer.
/// Fewer than N entries (or an unparsable one) falls back to the socket peer.
pub fn client_ip(h: &HeaderMap, peer: std::net::SocketAddr) -> String {
    let hops = trusted_hops();
    if hops > 0 {
        let parts = forwarded_for(h);
        if let Some(ip) = parts
            .len()
            .checked_sub(hops)
            .and_then(|i| parts.get(i))
            .and_then(|p| p.parse::<std::net::IpAddr>().ok())
        {
            return ip.to_string();
        }
    }
    peer.ip().to_string()
}

/// Request tags: at most 5, each 1-32 chars of a-z 0-9 - _ (so they can be matched exactly in the JSON text).
pub fn check_tags(tags: &[String]) -> Result<(), AppError> {
    if tags.len() > 5
        || tags.iter().any(|t| {
            t.is_empty()
                || t.len() > 32
                || !t
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        })
    {
        return Err(bad("tags: at most 5, each 1-32 chars of a-z 0-9 - _"));
    }
    Ok(())
}

#[derive(Clone)]
pub struct Log {
    tx: mpsc::Sender<(String, Entry)>,
    subjects: Subjects,
}

fn nullable(x: Option<&str>) -> Value {
    x.map_or(Value::Null, |s| Value::Text(s.to_string()))
}

impl Log {
    pub fn spawn(db: Arc<Database>, subjects: Subjects) -> Self {
        let (tx, mut rx) = mpsc::channel::<(String, Entry)>(20_000);
        tokio::spawn(async move {
            while let Some(first) = rx.recv().await {
                let mut batch = vec![first];
                let drain = |rx: &mut mpsc::Receiver<(String, Entry)>,
                             batch: &mut Vec<(String, Entry)>| {
                    while batch.len() < 500 {
                        match rx.try_recv() {
                            Ok(e) => batch.push(e),
                            Err(_) => break,
                        }
                    }
                };
                drain(&mut rx, &mut batch);
                if batch.len() < 100 {
                    tokio::time::sleep(Duration::from_millis(150)).await; // let a few more arrive: one transaction instead of many
                    drain(&mut rx, &mut batch);
                }
                if let Err(e) = insert(&db, &batch).await {
                    tracing::error!(error = ?e, rows = batch.len(), "could not write the access log; rows dropped");
                }
            }
        });
        Log { tx, subjects }
    }

    /// Fire and forget. The subject is hashed or dropped per `Subjects`.
    pub fn record(&self, mut e: Entry) {
        e.subject = match (self.subjects, e.subject.take()) {
            (Subjects::Off, _) | (_, None) => None,
            (Subjects::Plain, s) => s,
            (Subjects::Hash, Some(s)) => Some(hash_subject(&s)),
        };
        let ts = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        if self.tx.try_send((ts, e)).is_err() {
            tracing::warn!("access log queue is full; dropping a row");
        }
    }

    /// The value to look up in `subject_id`, for a subject the user typed.
    fn lookup_subject(&self, s: &str) -> String {
        if self.subjects == Subjects::Hash {
            hash_subject(s)
        } else {
            s.to_string()
        }
    }
}

fn hash_subject(s: &str) -> String {
    hex::encode(&Sha256::digest(format!("abacus:subject:{s}").as_bytes())[..8])
}

async fn insert(db: &Database, batch: &[(String, Entry)]) -> Result<(), AppError> {
    let c = db::connect(db).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    for (ts, e) in batch {
        tx.execute(
            "INSERT INTO access_log(ts, namespace, flag, env, event_id, subject_id, attempt, variant, value, reason, version, actor, outcome, key_name, client_name, ip, tags, country, region, plan, key_id)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)",
            params![
                ts.as_str(),
                e.namespace.as_str(),
                e.flag.as_str(),
                e.env.as_str(),
                nullable(e.event_id.as_deref()),
                nullable(e.subject.as_deref()),
                e.attempt.map_or(Value::Null, Value::Integer),
                e.variant.as_str(),
                e.value.as_str(),
                e.reason.as_str(),
                e.version,
                e.actor.as_str(),
                e.outcome,
                nullable(e.actor.strip_prefix("key:")),
                nullable(e.client.name.as_deref()),
                e.client.ip.as_str(),
                serde_json::to_string(&e.client.tags)?,
                nullable(e.country.as_deref()),
                nullable(e.region.as_deref()),
                nullable(e.plan.as_deref()),
                nullable(e.key_id.as_deref())
            ],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

// ---------- scope ----------

/// WHERE clause (and its parameters) limiting a read to what the caller may see and asked for.
struct Scope {
    sql: String,
    args: Vec<Value>,
}

struct Filters<'a> {
    namespace: &'a str,
    flag: Option<&'a str>,
    env: Option<&'a str>,
    since: Option<&'a str>,
    until: Option<&'a str>,
}

fn bad(m: &str) -> AppError {
    AppError::BadRequest(m.into())
}

fn check_time(t: Option<&str>, what: &str) -> Result<(), AppError> {
    match t {
        Some(t) if DateTime::parse_from_rfc3339(t).is_err() => Err(AppError::BadRequest(format!(
            "{what} must be an RFC 3339 time like 2026-12-03T09:30:00Z"
        ))),
        _ => Ok(()),
    }
}

fn scope(p: &Principal, f: &Filters) -> Result<Scope, AppError> {
    if !p.can_read(f.namespace, f.env) {
        return Err(AppError::Forbidden);
    }
    check_time(f.since, "since")?;
    check_time(f.until, "until")?;
    let mut sql = String::from("namespace = ?");
    let mut args = vec![Value::Text(f.namespace.into())];
    let mut and = |clause: &str, v: Value| {
        sql.push_str(" AND ");
        sql.push_str(clause);
        args.push(v);
    };
    if let Some(x) = f.flag {
        and("flag = ?", Value::Text(x.into()));
    }
    if let Some(x) = f.env {
        and("env = ?", Value::Text(x.into()));
    }
    if let Some(x) = f.since {
        and("ts >= ?", Value::Text(normalize(x)));
    }
    if let Some(x) = f.until {
        and("ts < ?", Value::Text(normalize(x)));
    }
    // without an environment filter, only environments the caller can read
    if f.env.is_none() && !p.perms.environments.iter().any(|e| e == "*") {
        if p.perms.environments.is_empty() {
            sql.push_str(" AND 0");
        } else {
            sql.push_str(&format!(
                " AND env IN ({})",
                vec!["?"; p.perms.environments.len()].join(",")
            ));
            args.extend(p.perms.environments.iter().map(|e| Value::Text(e.clone())));
        }
    }
    Ok(Scope { sql, args })
}

/// Same shape as stored timestamps (UTC, milliseconds, Z), so string comparison orders correctly.
fn normalize(t: &str) -> String {
    DateTime::parse_from_rfc3339(t).map_or_else(
        |_| t.to_string(),
        |d| {
            d.with_timezone(&Utc)
                .to_rfc3339_opts(SecondsFormat::Millis, true)
        },
    )
}

// ---------- browse ----------

#[derive(Deserialize)]
struct ListQ {
    namespace: String,
    flag: Option<String>,
    env: Option<String>,
    /// Contains-match.
    event_id: Option<String>,
    /// Exact subject as your service knows it; hashed here the way it was stored.
    subject_id: Option<String>,
    variant: Option<String>,
    reason: Option<String>,
    /// ok (default), unknown_flag, kind_mismatch or all.
    outcome: Option<String>,
    key_name: Option<String>,
    client_name: Option<String>,
    ip: Option<String>,
    country: Option<String>,
    region: Option<String>,
    plan: Option<String>,
    /// Only calls carrying this tag, e.g. test.
    tag: Option<String>,
    /// true = leave out calls tagged test.
    exclude_test: Option<bool>,
    since: Option<String>,
    until: Option<String>,
    sort: Option<String>,
    order: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

const COLS: &str = "id, ts, namespace, flag, env, event_id, subject_id, attempt, variant, value, reason, version, actor, outcome, key_name, client_name, ip, tags, country, region, plan";

fn row_json(r: &libsql::Row) -> Result<Json_, AppError> {
    Ok(json!({
        "id": r.get::<i64>(0)?, "ts": db::s(r, 1)?, "namespace": db::s(r, 2)?, "flag": db::s(r, 3)?, "env": db::s(r, 4)?,
        "event_id": db::opt(r, 5), "subject_id": db::opt(r, 6), "attempt": r.get::<Option<i64>>(7)?,
        "variant": db::s(r, 8)?, "value": serde_json::from_str::<Json_>(&db::s(r, 9)?).unwrap_or(Json_::Null),
        "reason": db::s(r, 10)?, "version": r.get::<i64>(11)?, "actor": db::s(r, 12)?,
        "outcome": db::s(r, 13)?, "key_name": db::opt(r, 14), "client_name": db::opt(r, 15), "ip": db::opt(r, 16),
        "tags": serde_json::from_str::<Json_>(&db::s(r, 17)?).unwrap_or(json!([])),
        "country": db::opt(r, 18), "region": db::opt(r, 19), "plan": db::opt(r, 20),
    }))
}

async fn list(State(s): State<AppState>, h: HeaderMap, Query(q): Query<ListQ>) -> R {
    let p = authenticate(&s, &h).await?;
    let mut sc = scope(
        &p,
        &Filters {
            namespace: &q.namespace,
            flag: q.flag.as_deref(),
            env: q.env.as_deref(),
            since: q.since.as_deref(),
            until: q.until.as_deref(),
        },
    )?;
    if let Some(e) = q.event_id.as_deref().filter(|e| !e.is_empty()) {
        // % and _ in what the user typed are literal
        sc.sql.push_str(" AND event_id LIKE ? ESCAPE '\\'");
        sc.args.push(Value::Text(format!(
            "%{}%",
            e.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        )));
    }
    if let Some(x) = q.subject_id.as_deref().filter(|e| !e.is_empty()) {
        sc.sql.push_str(" AND subject_id = ?");
        sc.args.push(Value::Text(s.access.lookup_subject(x)));
    }
    match q.outcome.as_deref().unwrap_or("ok") {
        "all" => {}
        o @ ("ok" | "unknown_flag" | "kind_mismatch") => {
            sc.sql.push_str(" AND outcome = ?");
            sc.args.push(Value::Text(o.into()));
        }
        _ => {
            return Err(bad(
                "outcome must be ok, unknown_flag, kind_mismatch or all",
            ));
        }
    }
    extra_filters(&mut sc, q.tag.as_deref(), q.exclude_test);
    for (col, v) in [
        ("variant", &q.variant),
        ("reason", &q.reason),
        ("key_name", &q.key_name),
        ("client_name", &q.client_name),
        ("ip", &q.ip),
        ("country", &q.country),
        ("region", &q.region),
        ("plan", &q.plan),
    ] {
        if let Some(v) = v.as_deref().filter(|v| !v.is_empty()) {
            sc.sql.push_str(&format!(" AND {col} = ?"));
            sc.args.push(Value::Text(v.into()));
        }
    }
    // sort is matched against a fixed list, never pasted into SQL
    let col = match q.sort.as_deref().unwrap_or("ts") {
        "ts" => "id",
        c @ ("event_id" | "subject_id" | "variant" | "reason" | "env" | "version" | "actor"
        | "flag" | "attempt" | "key_name" | "client_name" | "ip" | "country" | "region"
        | "plan") => c,
        _ => return Err(bad("unknown sort column")),
    };
    let dir = match q.order.as_deref().unwrap_or("desc") {
        "asc" => "ASC",
        "desc" => "DESC",
        _ => return Err(bad("order must be asc or desc")),
    };
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            &format!("SELECT COUNT(*) FROM access_log WHERE {}", sc.sql),
            sc.args.clone(),
        )
        .await?;
    let total = rows.next().await?.map_or(Ok(0), |r| r.get::<i64>(0))?;
    drop(rows);
    let mut args = sc.args;
    args.push(Value::Integer(limit));
    args.push(Value::Integer(offset));
    let mut rows = c.query(&format!("SELECT {COLS} FROM access_log WHERE {} ORDER BY {col} {dir}, id DESC LIMIT ? OFFSET ?", sc.sql), args).await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(row_json(&r)?);
    }
    Ok(Json(json!({ "total": total, "rows": out })))
}

/// Tags are stored as a JSON array of plain tokens, so `"tag"` (with quotes) matches exactly one element.
fn extra_filters(sc: &mut Scope, tag: Option<&str>, exclude_test: Option<bool>) {
    if let Some(t) = tag.filter(|t| {
        t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            && !t.is_empty()
    }) {
        sc.sql.push_str(" AND tags LIKE ?");
        sc.args.push(Value::Text(format!("%\"{t}\"%")));
    }
    if exclude_test == Some(true) {
        sc.sql.push_str(" AND tags NOT LIKE '%\"test\"%'");
    }
}

// ---------- analytics ----------

#[derive(Deserialize, Clone)]
struct StatsQ {
    namespace: String,
    flag: Option<String>,
    env: Option<String>,
    since: Option<String>,
    until: Option<String>,
    /// hour or day (default day).
    bucket: Option<String>,
    exclude_test: Option<bool>,
}

/// `SELECT <expr> AS k, COUNT(*) ... GROUP BY k` over the scope; `expr` is always a literal from this file.
async fn counts(
    c: &Connection,
    sc: &Scope,
    expr: &str,
    limit: i64,
) -> Result<Vec<Json_>, AppError> {
    let mut args = sc.args.clone();
    args.push(Value::Integer(limit));
    let mut rows = c.query(&format!("SELECT {expr} AS k, COUNT(*) AS n FROM access_log WHERE {} GROUP BY k ORDER BY n DESC LIMIT ?", sc.sql), args).await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(json!({ "key": db::opt(&r, 0), "count": r.get::<i64>(1)? }));
    }
    Ok(out)
}

/// The scope of a stats query. `ok_only` limits it to calls that served a variant.
fn stats_scope(p: &Principal, q: &StatsQ, ok_only: bool) -> Result<Scope, AppError> {
    let mut sc = scope(
        p,
        &Filters {
            namespace: &q.namespace,
            flag: q.flag.as_deref(),
            env: q.env.as_deref(),
            since: q.since.as_deref(),
            until: q.until.as_deref(),
        },
    )?;
    if ok_only {
        sc.sql.push_str(" AND outcome = 'ok'");
    }
    extra_filters(&mut sc, None, q.exclude_test);
    Ok(sc)
}
/// `expr` x variant counts for the `limit` most frequent values of `expr`, so a chart can show how each
/// country, plan, region or flag was split between variants. NULL values are left out.
async fn split_by_variant(
    c: &Connection,
    sc: &Scope,
    expr: &str,
    limit: i64,
) -> Result<Vec<Json_>, AppError> {
    let mut args = sc.args.clone();
    args.extend(sc.args.iter().cloned());
    args.push(Value::Integer(limit));
    let mut rows = c
        .query(
            &format!(
                "SELECT {expr}, variant, COUNT(*) FROM access_log
                 WHERE {w} AND {expr} IN (SELECT {expr} FROM access_log WHERE {w} AND {expr} IS NOT NULL GROUP BY 1 ORDER BY COUNT(*) DESC LIMIT ?)
                 GROUP BY 1, 2",
                w = sc.sql
            ),
            args,
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(
            json!({ "key": db::s(&r, 0)?, "variant": db::s(&r, 1)?, "count": r.get::<i64>(2)? }),
        );
    }
    Ok(out)
}
fn bucket_sql(b: Option<&str>) -> Result<&'static str, AppError> {
    match b.unwrap_or("day") {
        "hour" => Ok("substr(ts, 1, 13) || ':00:00Z'"),
        "day" => Ok("substr(ts, 1, 10)"),
        _ => Err(bad("bucket must be hour or day")),
    }
}
/// Calls per weekday (0 = Sunday) and hour of day, both in UTC like the stored times.
async fn heatmap(c: &Connection, sc: &Scope) -> Result<Vec<Json_>, AppError> {
    let mut rows = c.query(&format!("SELECT CAST(strftime('%w', substr(ts, 1, 10)) AS INTEGER), CAST(substr(ts, 12, 2) AS INTEGER), COUNT(*) FROM access_log WHERE {} GROUP BY 1, 2", sc.sql), sc.args.clone()).await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(
            json!({ "day": r.get::<i64>(0)?, "hour": r.get::<i64>(1)?, "count": r.get::<i64>(2)? }),
        );
    }
    Ok(out)
}
/// The window of the same length that ends where this one starts, for "vs the period before" comparisons.
fn previous_window(q: &StatsQ) -> Option<(String, String)> {
    let since = DateTime::parse_from_rfc3339(q.since.as_deref()?).ok()?;
    let until = q
        .until
        .as_deref()
        .and_then(|u| DateTime::parse_from_rfc3339(u).ok())
        .unwrap_or_else(|| Utc::now().fixed_offset());
    let len = until - since;
    (len > chrono::Duration::zero()).then(|| ((since - len).to_rfc3339(), since.to_rfc3339()))
}
/// (calls, calls that failed, distinct subjects) in a scope that covers every outcome.
async fn totals(c: &Connection, sc: &Scope) -> Result<(i64, i64, i64), AppError> {
    let mut r = c
        .query(
            &format!("SELECT COUNT(*), COALESCE(SUM(outcome != 'ok'), 0), COUNT(DISTINCT subject_id) FROM access_log WHERE {}", sc.sql),
            sc.args.clone(),
        )
        .await?;
    let r = r
        .next()
        .await?
        .ok_or_else(|| AppError::Internal("no totals".into()))?;
    Ok((r.get::<i64>(0)?, r.get::<i64>(1)?, r.get::<i64>(2)?))
}
/// Evaluation analytics for a namespace (optionally one flag / environment): totals and how they compare with the
/// period before, a time series per variant, failures over time, a weekday x hour heat map, and breakdowns by
/// variant, reason, flag, environment, caller and place, several of them split by the variant served.
async fn stats(State(s): State<AppState>, h: HeaderMap, Query(q): Query<StatsQ>) -> R {
    let p = authenticate(&s, &h).await?;
    let sc = stats_scope(&p, &q, true)?;
    let all = stats_scope(&p, &q, false)?;
    let bucket = bucket_sql(q.bucket.as_deref())?;
    let c = db::connect(&s.db).await?;
    let total = counts(&c, &sc, "'all'", 1)
        .await?
        .first()
        .map_or(0, |r| r["count"].as_i64().unwrap_or(0));
    let mut rows = c.query(&format!("SELECT {bucket} AS t, variant, COUNT(*) FROM access_log WHERE {} GROUP BY t, variant ORDER BY t", sc.sql), sc.args.clone()).await?;
    let mut series = vec![];
    while let Some(r) = rows.next().await? {
        series.push(
            json!({ "t": db::s(&r, 0)?, "variant": db::s(&r, 1)?, "count": r.get::<i64>(2)? }),
        );
    }
    drop(rows);
    let mut rows = c.query(&format!("SELECT {bucket} AS t, COUNT(*) FROM access_log WHERE {} AND outcome != 'ok' GROUP BY t ORDER BY t", all.sql), all.args.clone()).await?;
    let mut failed_series = vec![];
    while let Some(r) = rows.next().await? {
        failed_series.push(json!({ "t": db::s(&r, 0)?, "count": r.get::<i64>(1)? }));
    }
    drop(rows);
    let heatmap = heatmap(&c, &sc).await?;
    let mut r = c
        .query(
            &format!("SELECT COUNT(DISTINCT subject_id), COUNT(DISTINCT flag), COUNT(DISTINCT key_name), COUNT(DISTINCT ip), COUNT(DISTINCT client_name), COUNT(DISTINCT country), MIN(ts), MAX(ts) FROM access_log WHERE {}", sc.sql),
            sc.args.clone(),
        )
        .await?;
    let k = r
        .next()
        .await?
        .ok_or_else(|| AppError::Internal("no totals".into()))?;
    let (all_calls, failed, _) = totals(&c, &all).await?;
    let kpis = json!({
        "served": total, "calls": all_calls, "failed": failed,
        "subjects": k.get::<i64>(0)?, "flags": k.get::<i64>(1)?, "keys": k.get::<i64>(2)?,
        "ips": k.get::<i64>(3)?, "clients": k.get::<i64>(4)?, "countries": k.get::<i64>(5)?,
        "first_seen": db::opt(&k, 6), "last_seen": db::opt(&k, 7),
    });
    drop(r);
    let previous = match previous_window(&q) {
        Some((since, until)) => {
            let prev = StatsQ {
                since: Some(since),
                until: Some(until),
                ..q.clone()
            };
            let (calls, failed, subjects) = totals(&c, &stats_scope(&p, &prev, false)?).await?;
            json!({ "calls": calls, "failed": failed, "subjects": subjects })
        }
        None => Json_::Null,
    };
    // continents from the full country list, not the top 50
    let mut by_continent: std::collections::BTreeMap<&str, i64> = Default::default();
    for r in counts(&c, &sc, "country", 300).await? {
        let n = r["count"].as_i64().unwrap_or(0);
        let k = r["key"]
            .as_str()
            .and_then(crate::geo::continent_of)
            .unwrap_or("unknown");
        *by_continent.entry(k).or_default() += n;
    }
    let mut by_continent: Vec<_> = by_continent.into_iter().collect();
    by_continent.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    Ok(Json(json!({
        "total": total,
        "kpis": kpis,
        "previous": previous,
        "series": series,
        "failed_series": failed_series,
        "heatmap": heatmap,
        "by_outcome": counts(&c, &all, "outcome", 10).await?,
        "by_variant": counts(&c, &sc, "variant", 50).await?,
        "by_reason": counts(&c, &sc, "reason", 50).await?,
        "by_flag": counts(&c, &sc, "flag", 20).await?,
        "by_env": counts(&c, &sc, "env", 50).await?,
        "by_key": counts(&c, &sc, "key_name", 20).await?,
        "by_country": counts(&c, &sc, "country", 50).await?,
        "by_continent": by_continent.into_iter().map(|(k, n)| json!({ "key": k, "count": n })).collect::<Vec<_>>(),
        "by_region": counts(&c, &sc, "region", 50).await?,
        "by_plan": counts(&c, &sc, "plan", 50).await?,
        "by_ip": counts(&c, &sc, "ip", 20).await?,
        "by_attempt": counts(&c, &sc, "CASE WHEN attempt IS NULL THEN NULL ELSE 'attempt ' || attempt END", 10).await?,
        "by_version": counts(&c, &sc, "flag || ' v' || version", 20).await?,
        "by_client": counts(&c, &sc, "COALESCE(key_name, actor) || ' / ' || COALESCE(client_name, '(no client name)')", 20).await?,
        "flag_variants": split_by_variant(&c, &sc, "flag", 20).await?,
        "country_variants": split_by_variant(&c, &sc, "country", 10).await?,
        "region_variants": split_by_variant(&c, &sc, "region", 10).await?,
        "plan_variants": split_by_variant(&c, &sc, "plan", 10).await?,
        "env_variants": split_by_variant(&c, &sc, "env", 10).await?,
    })))
}
// ---------- change activity ----------
#[derive(Deserialize)]
struct ChangesQ {
    namespace: String,
    flag: Option<String>,
    env: Option<String>,
    since: Option<String>,
    until: Option<String>,
    /// hour or day (default day).
    bucket: Option<String>,
}
/// Who changed what in a namespace, from the audit log: changes over time and by action, person and flag.
/// The access log only knows evaluations; this is the other half of "usage".
async fn change_activity(State(s): State<AppState>, h: HeaderMap, Query(q): Query<ChangesQ>) -> R {
    let p = authenticate(&s, &h).await?;
    if !p.can_read(&q.namespace, None) {
        return Err(AppError::Forbidden);
    }
    check_time(q.since.as_deref(), "since")?;
    check_time(q.until.as_deref(), "until")?;
    let bucket = bucket_sql(q.bucket.as_deref())?;
    let opt = |o: &Option<String>| o.clone().map_or(Value::Null, Value::Text);
    // audit_log.ts has an offset and a varying fraction, so compare instants, not strings
    let w = "namespace = ?1 AND (?2 IS NULL OR flag = ?2) AND (?3 IS NULL OR env = ?3 OR env IS NULL)
             AND (?4 IS NULL OR julianday(ts) >= julianday(?4)) AND (?5 IS NULL OR julianday(ts) < julianday(?5))";
    let args = || {
        vec![
            Value::Text(q.namespace.clone()),
            opt(&q.flag),
            opt(&q.env),
            opt(&q.since),
            opt(&q.until),
        ]
    };
    let c = db::connect(&s.db).await?;
    let group = |expr: &str, limit: i64| {
        format!(
            "SELECT {expr} AS k, COUNT(*) FROM audit_log WHERE {w} GROUP BY k ORDER BY COUNT(*) DESC LIMIT {limit}"
        )
    };
    let mut out = serde_json::Map::new();
    for (name, expr, limit) in [
        ("by_action", "action", 30),
        ("by_actor", "actor", 20),
        ("by_flag", "flag", 20),
        ("by_env", "env", 20),
    ] {
        let mut rows = c.query(&group(expr, limit), args()).await?;
        let mut v = vec![];
        while let Some(r) = rows.next().await? {
            v.push(json!({ "key": db::opt(&r, 0), "count": r.get::<i64>(1)? }));
        }
        out.insert(name.into(), json!(v));
    }
    let mut rows = c
        .query(
            &format!(
                "SELECT {bucket} AS t, COUNT(*) FROM audit_log WHERE {w} GROUP BY t ORDER BY t"
            ),
            args(),
        )
        .await?;
    let mut series = vec![];
    while let Some(r) = rows.next().await? {
        series.push(json!({ "t": db::s(&r, 0)?, "count": r.get::<i64>(1)? }));
    }
    out.insert("series".into(), json!(series));
    out.insert(
        "total".into(),
        json!(
            series
                .iter()
                .map(|x| x["count"].as_i64().unwrap_or(0))
                .sum::<i64>()
        ),
    );
    Ok(Json(Json_::Object(out)))
}
// ---------- API key usage ----------
/// Per API key: calls, failures (unknown flag / wrong kind), distinct addresses and client names. Minted access keys
/// count under their generator. Only evaluations are logged, so a key used for anything else shows no calls here.
async fn key_usage(State(s): State<AppState>, h: HeaderMap, Query(q): Query<StatsQ>) -> R {
    let p = authenticate(&s, &h).await?;
    let mut sc = scope(
        &p,
        &Filters {
            namespace: &q.namespace,
            flag: q.flag.as_deref(),
            env: q.env.as_deref(),
            since: q.since.as_deref(),
            until: q.until.as_deref(),
        },
    )?;
    sc.sql.push_str(" AND key_name IS NOT NULL");
    extra_filters(&mut sc, None, q.exclude_test);
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            &format!(
                "SELECT key_name, COUNT(*), SUM(outcome = 'ok'), SUM(outcome != 'ok'), COUNT(DISTINCT ip), COUNT(DISTINCT client_name), MIN(ts), MAX(ts), substr(group_concat(DISTINCT ip), 1, 200)
                 FROM access_log WHERE {} GROUP BY key_name ORDER BY COUNT(*) DESC LIMIT 200",
                sc.sql
            ),
            sc.args,
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(json!({
            "key_name": db::s(&r, 0)?, "calls": r.get::<i64>(1)?, "ok": r.get::<i64>(2)?, "failed": r.get::<i64>(3)?,
            "ips": r.get::<i64>(4)?, "clients": r.get::<i64>(5)?, "first_seen": db::s(&r, 6)?, "last_seen": db::s(&r, 7)?,
            "ip_list": db::opt(&r, 8),
        }));
    }
    Ok(Json(json!(out)))
}
// ---------- unknown flags ----------

#[derive(Deserialize)]
struct UnknownQ {
    namespace: String,
    env: Option<String>,
    since: Option<String>,
    until: Option<String>,
}

/// Authorized callers asking for flags that do not exist, grouped by flag name and caller: the dead references in
/// your services. Newest first.
async fn unknown_flags(State(s): State<AppState>, h: HeaderMap, Query(q): Query<UnknownQ>) -> R {
    let p = authenticate(&s, &h).await?;
    let mut sc = scope(
        &p,
        &Filters {
            namespace: &q.namespace,
            flag: None,
            env: q.env.as_deref(),
            since: q.since.as_deref(),
            until: q.until.as_deref(),
        },
    )?;
    sc.sql.push_str(" AND outcome = 'unknown_flag'");
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            &format!(
                "SELECT flag, env, COALESCE(key_name, actor), client_name, COUNT(*), MIN(ts), MAX(ts), group_concat(DISTINCT ip), MAX(tags LIKE '%\"test\"%')
                 FROM access_log WHERE {} GROUP BY flag, env, COALESCE(key_name, actor), client_name ORDER BY MAX(id) DESC LIMIT 500",
                sc.sql
            ),
            sc.args,
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(json!({
            "flag": db::s(&r, 0)?, "env": db::s(&r, 1)?, "key_name": db::s(&r, 2)?, "client_name": db::opt(&r, 3), "count": r.get::<i64>(4)?,
            "first_seen": db::s(&r, 5)?, "last_seen": db::s(&r, 6)?, "ips": db::opt(&r, 7), "test": r.get::<i64>(8)? != 0,
        }));
    }
    Ok(Json(json!(out)))
}

// ---------- SQL ----------

#[derive(Deserialize)]
struct QueryBody {
    namespace: String,
    flag: Option<String>,
    env: Option<String>,
    since: Option<String>,
    until: Option<String>,
    sql: String,
}

/// Functions a query may call. Anything else (load_extension, zeroblob, randomblob, printf, fts3_tokenizer, ...) is denied.
const FUNCTIONS: &[&str] = &[
    "count",
    "sum",
    "avg",
    "min",
    "max",
    "total",
    "group_concat",
    "abs",
    "round",
    "length",
    "lower",
    "upper",
    "substr",
    "substring",
    "instr",
    "replace",
    "trim",
    "ltrim",
    "rtrim",
    "coalesce",
    "ifnull",
    "nullif",
    "iif",
    "typeof",
    "like",
    "glob",
    "date",
    "time",
    "datetime",
    "julianday",
    "strftime",
    "unixepoch",
    "json_extract",
    "json_array_length",
    "json_type",
    "row_number",
    "rank",
    "dense_rank",
    "percent_rank",
    "cume_dist",
    "ntile",
    "lag",
    "lead",
    "first_value",
    "last_value",
    "nth_value",
];

fn authorize(ctx: &AuthContext) -> Authorization {
    match ctx.action {
        AuthAction::Select => Authorization::Allow,
        AuthAction::Read {
            table_name: "access_log",
            ..
        } => Authorization::Allow,
        AuthAction::Function { function_name }
            if FUNCTIONS.contains(&function_name.to_ascii_lowercase().as_str()) =>
        {
            Authorization::Allow
        }
        _ => Authorization::Deny, // writes, PRAGMA, ATTACH, recursive CTEs, other tables, ...
    }
}

fn limit_slots() -> &'static Semaphore {
    static S: OnceLock<Semaphore> = OnceLock::new();
    S.get_or_init(|| Semaphore::new(4))
}

/// `sql` with the scoped CTE in front. A leading WITH of the user's is joined to ours, so their CTEs still work.
fn scoped_sql(scope: &str, sql: &str) -> Result<String, AppError> {
    // Anything naming the schema could address the real table, bypassing the CTE. (Also rejects a literal 'main'.)
    if sql
        .to_ascii_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|w| w == "main")
    {
        return Err(bad(
            "not allowed: the word main (a schema name) cannot appear in a query",
        ));
    }
    let head = format!(
        "WITH access_log AS (SELECT * FROM main.access_log WHERE {scope} ORDER BY id DESC LIMIT {SCAN_CAP})"
    );
    let user_with = sql
        .get(..4)
        .filter(|w| w.eq_ignore_ascii_case("with"))
        .and_then(|_| sql[4..].chars().next())
        .is_some_and(char::is_whitespace);
    Ok(if user_with {
        format!("{head}, {}", &sql[4..])
    } else {
        format!("{head} {sql}")
    })
}

/// Runs `sql` over the caller's slice of the log on `c`. Returns (columns, rows, more_rows_than_cap).
async fn run_scoped(
    c: Connection,
    sc: Scope,
    sql: &str,
) -> Result<(Vec<String>, Vec<Vec<Json_>>, bool), AppError> {
    let full = scoped_sql(&sc.sql, sql)?;
    c.execute("PRAGMA query_only = ON", ()).await.ok(); // belt and braces; the authorizer is the real wall
    // fails closed: a remote connection cannot host the authorizer, so it gets no SQL box rather than an unguarded one
    c.authorizer(Some(Arc::new(authorize))).map_err(|_| bad("the SQL box needs a local libSQL database file; it is unavailable on a remote database"))?;
    // A plain thread, not a task: the query blocks its own thread, so the watchdog must not depend on the executor.
    let (done, waiting) = std::sync::mpsc::channel::<()>();
    {
        let c = c.clone();
        std::thread::spawn(move || {
            if matches!(
                waiting.recv_timeout(QUERY_TIMEOUT),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                let _ = c.interrupt();
            }
        });
    }
    let result = async {
        let mut rs = c.query(&full, sc.args).await?;
        let cols: Vec<String> = (0..rs.column_count())
            .map(|i| rs.column_name(i).unwrap_or("").to_string())
            .collect();
        let mut out = vec![];
        let mut more = false;
        while let Some(r) = rs.next().await? {
            if out.len() == RESULT_CAP {
                more = true;
                break;
            }
            out.push(
                (0..cols.len() as i32)
                    .map(|i| match r.get_value(i) {
                        Ok(Value::Integer(n)) => json!(n),
                        Ok(Value::Real(f)) => json!(f),
                        Ok(Value::Text(t)) => json!(t),
                        Ok(Value::Blob(b)) => json!(format!("<{} bytes>", b.len())),
                        _ => Json_::Null,
                    })
                    .collect(),
            );
        }
        Ok::<_, libsql::Error>((cols, out, more))
    }
    .await;
    drop(done); // tells the watchdog the query finished
    result.map_err(|e| {
        let m = e.to_string();
        if m.contains("interrupt") {
            AppError::BadRequest(format!("the query ran longer than {}s and was stopped", QUERY_TIMEOUT.as_secs()))
        } else if m.contains("not authorized") || m.contains("prohibited") {
            AppError::BadRequest("not allowed: only SELECT over the access_log table, with plain functions, is permitted".into())
        } else {
            AppError::BadRequest(format!("SQL error: {}", m.trim_start_matches("SQLite failure: ").trim_matches('`')))
        }
    })
}

async fn query(State(s): State<AppState>, h: HeaderMap, Json(b): Json<QueryBody>) -> R {
    let p = authenticate(&s, &h).await?;
    let sql = b.sql.trim().trim_end_matches(';').trim();
    if sql.is_empty() {
        return Err(bad("write a query"));
    }
    if sql.len() > MAX_SQL_LEN {
        return Err(bad("query is too long"));
    }
    if sql.contains(';') {
        return Err(bad("one statement at a time"));
    }
    let sc = scope(
        &p,
        &Filters {
            namespace: &b.namespace,
            flag: b.flag.as_deref(),
            env: b.env.as_deref(),
            since: b.since.as_deref(),
            until: b.until.as_deref(),
        },
    )?;
    scoped_sql(&sc.sql, sql)?; // reject early, before taking a slot

    // how many rows the query can see (stops counting one past the cap, which tells us the window cut something off)
    let c = db::connect(&s.db).await?;
    let mut args = sc.args.clone();
    args.push(Value::Integer(SCAN_CAP + 1));
    let mut rs = c
        .query(
            &format!(
                "SELECT COUNT(*) FROM (SELECT 1 FROM access_log WHERE {} LIMIT ?)",
                sc.sql
            ),
            args,
        )
        .await?;
    let seen = rs.next().await?.map_or(Ok(0), |r| r.get::<i64>(0))?;
    drop(rs);

    let _slot = limit_slots()
        .acquire()
        .await
        .map_err(|_| AppError::Internal("query slots closed".into()))?;
    let sql = sql.to_string();
    let c = db::connect(&s.db).await?; // its own connection: the authorizer must not outlive this query
    // SQLite runs synchronously, so keep it off the async workers
    let handle = tokio::runtime::Handle::current();
    let (columns, out, more) =
        tokio::task::spawn_blocking(move || handle.block_on(run_scoped(c, sc, &sql)))
            .await
            .map_err(|e| AppError::Internal(format!("query task failed: {e}")))??;
    Ok(Json(json!({
        "columns": columns, "rows": out, "row_limit": RESULT_CAP, "more_rows": more,
        "scanned": seen.min(SCAN_CAP), "scan_limit": SCAN_CAP, "windowed": seen > SCAN_CAP,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEMA: &str = concat!(
        include_str!("../migrations/0004_access_log.sql"),
        include_str!("../migrations/0007_access_log_clients.sql"),
        include_str!("../migrations/0015_access_log_targeting.sql"),
        include_str!("../migrations/0018_access_log_key_id.sql")
    );

    /// A real table with `n` rows in two namespaces: "default" (n rows) and "other" (5 rows the caller must never see).
    async fn setup(n: i64) -> (Connection, Scope) {
        let d = libsql::Builder::new_local(":memory:")
            .build()
            .await
            .unwrap();
        let c = d.connect().unwrap();
        c.execute_batch(SCHEMA).await.unwrap();
        c.execute_batch("CREATE TABLE users(id TEXT); INSERT INTO users VALUES ('secret');")
            .await
            .unwrap();
        for i in 0..n + 5 {
            let ns = if i < n { "default" } else { "other" };
            let v = if i % 4 == 0 { "b" } else { "a" };
            c.execute(
                "INSERT INTO access_log(ts, namespace, flag, env, event_id, variant, value, reason, version, actor) VALUES (?1,?2,'f','dev',?3,?4,'true','percentage',1,'key:ci')",
                params![format!("2026-01-01T00:00:{:02}.000Z", i % 60), ns, format!("evt-{i}"), v],
            )
            .await
            .unwrap();
        }
        (
            c,
            Scope {
                sql: "namespace = ?".into(),
                args: vec![Value::Text("default".into())],
            },
        )
    }

    #[tokio::test]
    async fn targeting_attributes_are_stored() {
        let path = std::env::temp_dir().join(format!("abacus-al-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let d = libsql::Builder::new_local(&path).build().await.unwrap();
        d.connect().unwrap().execute_batch(SCHEMA).await.unwrap();
        let e = |country: Option<&str>| Entry {
            namespace: "default".into(),
            flag: "f".into(),
            env: "dev".into(),
            event_id: None,
            subject: None,
            attempt: None,
            variant: "true".into(),
            value: "true".into(),
            reason: "rule".into(),
            version: 1,
            actor: "key:ci".into(),
            key_id: None,
            outcome: "ok",
            client: Client::default(),
            country: country.map(Into::into),
            region: country.map(|c| format!("{c}-CA")),
            plan: Some("pro".into()),
        };
        let ts = "2026-01-01T00:00:00.000Z".to_string();
        insert(&d, &[(ts.clone(), e(Some("US"))), (ts, e(None))])
            .await
            .unwrap();
        let c = d.connect().unwrap();
        let mut r = c
            .query(&format!("SELECT {COLS} FROM access_log ORDER BY id"), ())
            .await
            .unwrap();
        let a = row_json(&r.next().await.unwrap().unwrap()).unwrap();
        assert_eq!(
            (&a["country"], &a["region"], &a["plan"]),
            (&json!("US"), &json!("US-CA"), &json!("pro"))
        );
        let b = row_json(&r.next().await.unwrap().unwrap()).unwrap();
        assert_eq!((&b["country"], &b["region"]), (&Json_::Null, &Json_::Null));
        drop(r);
        let _ = std::fs::remove_file(&path);
    }
    #[tokio::test]
    async fn analytics_queries_split_and_count() {
        let (c, sc) = setup(100).await; // 25 of 100 are variant b; 2026-01-01 is a Thursday, hour 0
        let split = split_by_variant(&c, &sc, "flag", 5).await.unwrap();
        let n = |v: &str| {
            split
                .iter()
                .find(|r| r["variant"] == v)
                .map(|r| r["count"].clone())
        };
        assert_eq!((n("a"), n("b")), (Some(json!(75)), Some(json!(25))));
        assert_eq!(
            heatmap(&c, &sc).await.unwrap(),
            [json!({ "day": 4, "hour": 0, "count": 100 })]
        );
        assert_eq!(totals(&c, &sc).await.unwrap(), (100, 0, 0));
        assert_eq!(
            bucket_sql(Some("hour")).unwrap(),
            "substr(ts, 1, 13) || ':00:00Z'"
        );
        assert!(bucket_sql(Some("week")).is_err());
        let q = StatsQ {
            namespace: "default".into(),
            flag: None,
            env: None,
            since: Some("2026-01-02T00:00:00Z".into()),
            until: Some("2026-01-03T00:00:00Z".into()),
            bucket: None,
            exclude_test: None,
        };
        let (a, b) = previous_window(&q).unwrap();
        assert_eq!(
            (a.as_str(), b.as_str()),
            ("2026-01-01T00:00:00+00:00", "2026-01-02T00:00:00+00:00")
        );
    }
    async fn run(sql: &str) -> Result<(Vec<String>, Vec<Vec<Json_>>, bool), AppError> {
        let (c, sc) = setup(100).await;
        run_scoped(c, sc, sql).await
    }

    fn msg(e: AppError) -> String {
        match e {
            AppError::BadRequest(m) => m,
            _ => "other".into(),
        }
    }

    #[tokio::test]
    async fn answers_ordinary_queries() {
        let (cols, out, _) = run("WITH x AS (SELECT variant, COUNT(*) n FROM access_log GROUP BY variant) SELECT variant, n, round(100.0*n/(SELECT COUNT(*) FROM access_log),1) pct FROM x ORDER BY n DESC").await.unwrap();
        assert_eq!(cols, ["variant", "n", "pct"]);
        assert_eq!(out[0][0], "a");
        assert_eq!(out[0][1], 75);
        assert!(run("SELECT event_id FROM access_log WHERE event_id LIKE 'evt-1%' ORDER BY id DESC LIMIT 3").await.unwrap().1.len() == 3);
    }

    #[tokio::test]
    async fn only_the_callers_slice_is_visible() {
        // the 5 rows of namespace "other" exist in the same table but not behind the CTE
        assert_eq!(
            run("SELECT COUNT(*) FROM access_log").await.unwrap().1[0][0],
            100
        );
        assert_eq!(
            run("SELECT COUNT(*) FROM access_log WHERE namespace = 'other'")
                .await
                .unwrap()
                .1[0][0],
            0
        );
        // ways of naming the real table past the CTE are refused before they run
        for sql in [
            "SELECT COUNT(*) FROM main.access_log",
            "SELECT COUNT(*) FROM \"main\".\"access_log\"",
            "SELECT COUNT(*) FROM [MAIN].access_log",
            "SELECT COUNT(*) FROM `main`.access_log",
        ] {
            assert!(
                msg(run(sql).await.expect_err(sql)).starts_with("not allowed"),
                "{sql}"
            );
        }
        // redefining the CTE is an error, not a way around it
        assert!(
            run("WITH access_log AS (SELECT 1) SELECT * FROM access_log")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn the_authorizer_refuses_everything_else() {
        for sql in [
            "SELECT * FROM sqlite_master",
            "SELECT * FROM users",
            "SELECT name FROM pragma_table_info('access_log')",
            "DELETE FROM access_log",
            "INSERT INTO access_log(id) VALUES (999)",
            "UPDATE access_log SET variant = 'x'",
            "DROP TABLE access_log",
            "CREATE TABLE t(x)",
            "PRAGMA table_info(access_log)",
            "ATTACH DATABASE '/tmp/x.db' AS x",
            "SELECT zeroblob(1000000000)",
            "SELECT randomblob(100)",
            "SELECT printf('%1000000d', 1)",
            "SELECT load_extension('x')",
            "WITH RECURSIVE r(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM r) SELECT count(*) FROM r",
        ] {
            // refused either by the authorizer or, for statements that cannot follow a WITH at all, by the parser
            let m = msg(run(sql).await.expect_err(sql));
            assert!(
                m.starts_with("not allowed") || m.contains("syntax error"),
                "{sql} -> {m}"
            );
        }
    }

    #[tokio::test]
    async fn the_real_data_survives_the_attempts() {
        let (c, sc) = setup(100).await;
        let _ = run_scoped(
            c.clone(),
            Scope {
                sql: sc.sql.clone(),
                args: sc.args.clone(),
            },
            "DELETE FROM access_log",
        )
        .await;
        let n = c
            .query("SELECT COUNT(*) FROM access_log", ())
            .await
            .unwrap()
            .next()
            .await
            .unwrap()
            .unwrap()
            .get::<i64>(0)
            .unwrap();
        assert_eq!(n, 105);
    }

    #[tokio::test]
    async fn a_runaway_query_is_stopped() {
        let (c, sc) = setup(3000).await;
        let t = std::time::Instant::now();
        let m = msg(run_scoped(
            c,
            sc,
            "SELECT COUNT(*) FROM access_log a, access_log b, access_log c",
        )
        .await
        .unwrap_err());
        assert!(m.contains("was stopped"), "{m}");
        assert!(t.elapsed() < Duration::from_secs(8));
    }

    #[test]
    fn tags_and_client_name_are_checked() {
        assert!(check_tags(&["test".into(), "load-1".into()]).is_ok());
        for bad in ["", "Test", "a b", "x\"y", &"a".repeat(33)] {
            assert!(check_tags(&[bad.into()]).is_err(), "{bad}");
        }
        assert!(check_tags(&vec!["a".to_string(); 6]).is_err());
        let mut h = HeaderMap::new();
        h.insert("x-client-name", " billing-svc ".parse().unwrap());
        assert_eq!(client_name(&h).as_deref(), Some("billing-svc"));
        assert_eq!(client_name(&HeaderMap::new()), None);
        // no trusted proxy configured: a forged X-Forwarded-For is ignored
        h.insert("x-forwarded-for", "6.6.6.6".parse().unwrap());
        assert_eq!(client_ip(&h, "10.0.0.7:1234".parse().unwrap()), "10.0.0.7");
    }

    #[test]
    fn hashing_is_stable_and_hides_the_id() {
        assert_eq!(hash_subject("alice"), hash_subject("alice"));
        assert_ne!(hash_subject("alice"), hash_subject("bob"));
        assert!(!hash_subject("alice").contains("alice"));
    }
}
