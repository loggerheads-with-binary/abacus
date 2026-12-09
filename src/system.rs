//! Admin-only operations: diagnostic email, per-kind data export/import, and access-log and audit-log truncation.
//! Export/import is table-driven: each kind is a list of tables, rows travel as JSON objects keyed by column name,
//! and import upserts by primary key inside one transaction. The access log is deliberately not exportable.
//! Not carried over: sessions, passkeys (bound to this host's WebAuthn origin) and login challenges.

use crate::{
    AppState,
    api::{R, bad},
    auth::{Principal, authenticate, ts},
    db::{self, Target},
    error::AppError,
};
use axum::{
    Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, Path, State},
    http::HeaderMap,
    routing::{get, post},
};
use chrono::{Duration, Utc};
use libsql::{Connection, TransactionBehavior, Value, params};
use serde::Deserialize;
use serde_json::{Map, Value as J, json};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/system/test-email", post(test_email))
        .route("/v1/system/network", get(network))
        .route("/v1/system/export/:kind", get(export))
        .route(
            "/v1/system/import/:kind",
            post(import).layer(DefaultBodyLimit::max(64 << 20)),
        )
        .route("/v1/system/access-log/truncate", post(truncate))
        .route("/v1/system/audit-log/truncate", post(truncate_audit))
}

/// What the server sees of this very request, for working out `ABACUS_TRUSTED_PROXY_HOPS` (the dashboard compares it
/// with the browser's public address). Admin only: it reveals proxy addresses.
async fn network(
    State(s): State<AppState>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    h: HeaderMap,
) -> Result<impl axum::response::IntoResponse, AppError> {
    authenticate(&s, &h).await?.require_admin()?;
    // a cached answer would describe somebody else's request
    Ok((
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "peer": peer.ip().to_string(),
            "forwarded_for": crate::accesslog::forwarded_for(&h),
            "trusted_hops": crate::accesslog::trusted_hops(),
            "client_ip": crate::accesslog::client_ip(&h, peer),
        })),
    ))
}
/// (kind, tables). Credentials material (users, api_keys) is limited to the super admin.
const KINDS: &[(&str, &[&str])] = &[
    ("users", &["users"]),
    ("api_keys", &["api_keys"]),
    (
        "flags",
        &[
            "flags",
            "flag_configs",
            "flag_versions",
            "flag_env_versions",
            "flag_version_comments",
            "tags",
            "flag_tags",
        ],
    ),
    ("schemas", &["json_schemas"]),
    (
        "geo",
        &["regions", "region_aliases", "country_groups", "plans"],
    ),
    (
        "other",
        &[
            "namespaces",
            "environments",
            "approvals",
            "approval_decisions",
            "audit_log",
        ],
    ),
];

fn tables(p: &Principal, kind: &str) -> Result<&'static [&'static str], AppError> {
    p.require_admin()?;
    let (_, t) = KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .ok_or_else(|| bad("kind must be one of users, api_keys, flags, schemas, geo, other"))?;
    if matches!(kind, "users" | "api_keys") && p.user()?.role != "super_admin" {
        return Err(AppError::Denied(
            "only the super admin can export or import users and API keys".into(),
        ));
    }
    Ok(t)
}

// ---------- diagnostic email ----------

#[derive(Deserialize, Default)]
struct TestEmail {
    /// Defaults to the caller's own address.
    to: Option<String>,
}

async fn test_email(State(s): State<AppState>, h: HeaderMap, body: Option<Json<TestEmail>>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    let to = match body.and_then(|b| b.0.to).filter(|t| !t.trim().is_empty()) {
        Some(t) => crate::auth::normalize_email(&t)
            .ok_or_else(|| bad("that is not a valid email address"))?,
        None => p
            .user()?
            .email
            .clone()
            .ok_or_else(|| bad("you have no email on your profile; pass `to`"))?,
    };
    #[cfg(feature = "email")]
    {
        let Some(mail) = &s.mail else {
            return Err(bad("email is turned off: set ABACUS_EMAIL_ENABLED=true"));
        };
        mail.diagnostic(to.clone())
            .await
            .map_err(|e| AppError::Internal(format!("the mail transport refused it: {e}")))?;
        let c = db::connect(&s.db).await?;
        db::audit(
            &c,
            &p.actor,
            "system.test_email",
            Target::default(),
            None,
            Some(&json!({ "to": to })),
        )
        .await?;
        Ok(Json(json!({ "sent_to": to })))
    }
    #[cfg(not(feature = "email"))]
    {
        let _ = to;
        Err(bad(
            "this build has no email support (build with the email-smtp or email-ses feature)",
        ))
    }
}

// ---------- export / import ----------

fn to_json(v: Value) -> Result<J, AppError> {
    Ok(match v {
        Value::Null => J::Null,
        Value::Integer(i) => json!(i),
        Value::Real(f) => json!(f),
        Value::Text(t) => J::String(t),
        Value::Blob(_) => {
            return Err(AppError::Internal(
                "binary column in an exported table".into(),
            ));
        }
    })
}

fn from_json(v: &J) -> Result<Value, AppError> {
    Ok(match v {
        J::Null => Value::Null,
        J::Bool(b) => Value::Integer(*b as i64),
        J::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Real(n.as_f64().unwrap_or(0.0)), Value::Integer),
        J::String(t) => Value::Text(t.clone()),
        _ => return Err(bad("row values must be strings, numbers, booleans or null")),
    })
}

/// (column names, primary-key column names). Table names come from `KINDS`, never from the request.
async fn columns(c: &Connection, table: &str) -> Result<(Vec<String>, Vec<String>), AppError> {
    let mut rows = c.query(&format!("PRAGMA table_info({table})"), ()).await?;
    let (mut all, mut pk) = (vec![], vec![]);
    while let Some(r) = rows.next().await? {
        let name = db::s(&r, 1)?;
        if r.get::<i64>(5)? > 0 {
            pk.push(name.clone());
        }
        all.push(name);
    }
    Ok((all, pk))
}

async fn export(State(s): State<AppState>, h: HeaderMap, Path(kind): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    let tables = tables(&p, &kind)?;
    let c = db::connect(&s.db).await?;
    let mut out = Map::new();
    for t in tables {
        let mut rows = c.query(&format!("SELECT * FROM {t}"), ()).await?;
        let mut list = vec![];
        while let Some(r) = rows.next().await? {
            let mut o = Map::new();
            for i in 0..r.column_count() {
                o.insert(
                    r.column_name(i).unwrap_or_default().to_string(),
                    to_json(r.get_value(i)?)?,
                );
            }
            list.push(J::Object(o));
        }
        out.insert(t.to_string(), J::Array(list));
    }
    db::audit(
        &c,
        &p.actor,
        "system.export",
        Target::default(),
        None,
        Some(&json!({ "kind": kind })),
    )
    .await?;
    Ok(Json(
        json!({ "abacus_export": 1, "kind": kind, "exported_at": ts(Utc::now()), "tables": out }),
    ))
}

async fn import(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(kind): Path<String>,
    Json(doc): Json<J>,
) -> R {
    let p = authenticate(&s, &h).await?;
    let tables = tables(&p, &kind)?;
    if doc["abacus_export"] != 1 || doc["kind"] != kind.as_str() {
        return Err(bad(&format!("not an Abacus '{kind}' export")));
    }
    let c = db::connect(&s.db).await?;
    // Rows may arrive before their parents; foreign keys are checked once, at the end, so order does not matter.
    let _ = c.query("PRAGMA foreign_keys = OFF", ()).await;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    let mut counts = Map::new();
    for t in tables {
        let Some(rows) = doc["tables"].get(*t) else {
            continue;
        };
        let rows = rows
            .as_array()
            .ok_or_else(|| bad(&format!("tables.{t} must be an array")))?;
        let (all, pk) = columns(&tx, t).await?;
        for row in rows {
            let o = row
                .as_object()
                .ok_or_else(|| bad(&format!("tables.{t} must hold objects")))?;
            if let Some(k) = o.keys().find(|k| !all.contains(k)) {
                return Err(bad(&format!(
                    "{t}: unknown column '{k}' (is the export from a newer version?)"
                )));
            }
            if let Some(k) = pk.iter().find(|k| !o.contains_key(*k)) {
                return Err(bad(&format!("{t}: row is missing '{k}'")));
            }
            let cols: Vec<&String> = o.keys().collect();
            let set: Vec<String> = cols
                .iter()
                .filter(|k| !pk.contains(k))
                .map(|k| format!("\"{k}\" = excluded.\"{k}\""))
                .collect();
            let conflict = if set.is_empty() {
                "DO NOTHING".to_string()
            } else {
                format!("DO UPDATE SET {}", set.join(", "))
            };
            let sql = format!(
                "INSERT INTO {t}({}) VALUES ({}) ON CONFLICT({}) {conflict}",
                cols.iter()
                    .map(|k| format!("\"{k}\""))
                    .collect::<Vec<_>>()
                    .join(", "),
                vec!["?"; cols.len()].join(", "),
                pk.iter()
                    .map(|k| format!("\"{k}\""))
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            let args = cols
                .iter()
                .map(|k| from_json(&o[*k]))
                .collect::<Result<Vec<_>, _>>()?;
            tx.execute(&sql, args)
                .await
                .map_err(|e| bad(&format!("{t}: {e}")))?;
        }
        counts.insert(t.to_string(), json!(rows.len()));
    }
    let mut broken = tx.query("PRAGMA foreign_key_check", ()).await?;
    if let Some(r) = broken.next().await? {
        return Err(bad(&format!(
            "import would leave {} rows pointing at missing {} rows; import the parent data first",
            db::s(&r, 0)?,
            db::s(&r, 2)?
        )));
    }
    drop(broken);
    db::audit(
        &tx,
        &p.actor,
        "system.import",
        Target::default(),
        None,
        Some(&json!({ "kind": kind, "rows": counts })),
    )
    .await?;
    tx.commit().await?;
    crate::geo::invalidate();
    if s.cache.enabled() {
        let mut rows = c.query("SELECT namespace, flag_key FROM flags", ()).await?;
        while let Some(r) = rows.next().await? {
            s.cache.drop_flag(&db::s(&r, 0)?, &db::s(&r, 1)?).await;
        }
    }
    Ok(Json(json!({ "imported": counts })))
}

// ---------- access log ----------

#[derive(Deserialize)]
struct Truncate {
    /// Rows from the last N days stay; 0 empties the log.
    keep_days: i64,
}

async fn truncate(State(s): State<AppState>, h: HeaderMap, Json(b): Json<Truncate>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    if !(0..=3650).contains(&b.keep_days) {
        return Err(bad("keep_days must be 0 to 3650"));
    }
    let c = db::connect(&s.db).await?;
    let cutoff = ts(Utc::now() - Duration::days(b.keep_days));
    let deleted = c
        .execute(
            "DELETE FROM access_log WHERE ts < ?1",
            params![cutoff.as_str()],
        )
        .await?;
    // minted access keys that expired before the cutoff go with the log rows that mention them
    let keys_deleted = c
        .execute(
            "DELETE FROM api_keys WHERE kind = 'access' AND expires_at < ?1",
            params![cutoff.as_str()],
        )
        .await?;
    db::audit(
        &c,
        &p.actor,
        "system.access_log.truncate",
        Target::default(),
        None,
        Some(&json!({ "keep_days": b.keep_days, "deleted": deleted, "access_keys_deleted": keys_deleted })),
    )
    .await?;
    Ok(Json(
        json!({ "deleted": deleted, "access_keys_deleted": keys_deleted, "kept_since": cutoff }),
    ))
}

/// The audit trail always keeps at least this many days, whatever the request asks for.
const AUDIT_MIN_KEEP_DAYS: i64 = 7;

#[derive(Deserialize)]
struct TruncateAudit {
    /// Rows from the last N days stay; at least 7.
    keep_days: i64,
}

async fn truncate_audit(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<TruncateAudit>,
) -> R {
    let p = authenticate(&s, &h).await?;
    if p.user()?.role != "super_admin" {
        return Err(AppError::Denied(
            "only the super admin can truncate the audit log".into(),
        ));
    }
    if !(AUDIT_MIN_KEEP_DAYS..=3650).contains(&b.keep_days) {
        return Err(bad("keep_days must be 7 to 3650 for the audit log"));
    }
    let c = db::connect(&s.db).await?;
    let cutoff = ts(Utc::now() - Duration::days(b.keep_days));
    // audit_log.ts comes from to_rfc3339 (offset, varying fraction digits), so compare instants, not strings
    let deleted = c
        .execute(
            "DELETE FROM audit_log WHERE julianday(ts) < julianday(?1)",
            params![cutoff.as_str()],
        )
        .await?;
    db::audit(
        &c,
        &p.actor,
        "system.audit_log.truncate",
        Target::default(),
        None,
        Some(&json!({ "keep_days": b.keep_days, "deleted": deleted })),
    )
    .await?;
    Ok(Json(json!({ "deleted": deleted, "kept_since": cutoff })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_values_map_to_sql_and_nested_ones_are_refused() {
        assert!(matches!(
            from_json(&json!(true)).unwrap(),
            Value::Integer(1)
        ));
        assert!(matches!(from_json(&json!(1.5)).unwrap(), Value::Real(_)));
        assert!(from_json(&json!({ "a": 1 })).is_err());
    }
}
