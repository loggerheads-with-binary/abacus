//! libSQL access. The schema is NOT managed here: apply `init.sql` and `migrations/*.sql` externally.

use crate::{error::AppError, model::*};
use chrono::Utc;
use libsql::{Builder, Connection, Database, Row, Value, params};
use std::time::Duration;

/// `libsql://`, `http(s)://` -> remote (Turso / sqld, needs a token); anything else is a local file path.
pub async fn open(url: &str, token: Option<String>) -> Result<Database, libsql::Error> {
    if url.starts_with("libsql://") || url.starts_with("http://") || url.starts_with("https://") {
        Builder::new_remote(url.to_string(), token.unwrap_or_default())
            .build()
            .await
    } else {
        Builder::new_local(url).build().await
    }
}

pub async fn connect(db: &Database) -> Result<Connection, AppError> {
    let c = db.connect()?;
    // Best effort: remote servers may own these settings and reject them.
    let _ = c.busy_timeout(Duration::from_secs(5));
    let _ = c.query("PRAGMA foreign_keys = ON", ()).await;
    Ok(c)
}

pub fn s(r: &Row, i: i32) -> Result<String, AppError> {
    Ok(r.get::<String>(i)?)
}

pub fn opt(r: &Row, i: i32) -> Option<String> {
    match r.get_value(i) {
        Ok(libsql::Value::Text(t)) => Some(t),
        _ => None,
    }
}

fn nullable(x: Option<&str>) -> libsql::Value {
    x.map_or(libsql::Value::Null, |s| libsql::Value::Text(s.to_string()))
}

pub fn kind_str(k: Kind) -> &'static str {
    match k {
        Kind::Boolean => "boolean",
        Kind::Multivariate => "multivariate",
    }
}

pub async fn exists(c: &Connection, table: &'static str, name: &str) -> Result<bool, AppError> {
    let mut r = c
        .query(
            &format!("SELECT 1 FROM {table} WHERE name = ?1"),
            params![name],
        )
        .await?;
    Ok(r.next().await?.is_some())
}

/// Usernames named as approvers of an environment. Unknown environments have none.
pub async fn env_approvers(c: &Connection, env: &str) -> Result<Vec<String>, AppError> {
    let mut rows = c
        .query(
            "SELECT approvers FROM environments WHERE name = ?1",
            params![env],
        )
        .await?;
    Ok(match rows.next().await? {
        Some(r) => serde_json::from_str(&s(&r, 0)?)?,
        None => vec![],
    })
}

/// Approvals a promotion INTO this environment needs (0 = none). Unknown environments count as 0.
pub async fn env_required(c: &Connection, env: &str) -> Result<i64, AppError> {
    let mut rows = c
        .query(
            "SELECT required_approvals FROM environments WHERE name = ?1",
            params![env],
        )
        .await?;
    Ok(match rows.next().await? {
        Some(r) => r.get::<i64>(0)?,
        None => 0,
    })
}

/// Promotion pipeline rules of one environment. Unknown environments get the permissive defaults.
pub struct EnvRules {
    pub direct_writes: bool,
    pub promotes_to: Vec<String>,
    pub copy_from: Vec<String>,
}
pub async fn env_rules(c: &Connection, env: &str) -> Result<EnvRules, AppError> {
    let mut rows = c
        .query(
            "SELECT direct_writes, promotes_to, copy_from FROM environments WHERE name = ?1",
            params![env],
        )
        .await?;
    Ok(match rows.next().await? {
        Some(r) => EnvRules {
            direct_writes: r.get::<i64>(0)? != 0,
            promotes_to: serde_json::from_str(&s(&r, 1)?)?,
            copy_from: serde_json::from_str(&s(&r, 2)?)?,
        },
        None => EnvRules {
            direct_writes: true,
            promotes_to: vec!["*".into()],
            copy_from: vec![],
        },
    })
}
pub async fn get_flag(c: &Connection, ns: &str, key: &str) -> Result<Option<Flag>, AppError> {
    let mut rows = c
        .query(
            "SELECT kind, description, variants, icon FROM flags WHERE namespace = ?1 AND flag_key = ?2",
            params![ns, key],
        )
        .await?;
    let Some(r) = rows.next().await? else {
        return Ok(None);
    };
    Ok(Some(Flag {
        namespace: ns.into(),
        key: key.into(),
        kind: serde_json::from_value(serde_json::Value::String(s(&r, 0)?))?,
        description: s(&r, 1)?,
        variants: serde_json::from_str(&s(&r, 2)?)?,
        icon: r.get::<Option<String>>(3)?,
    }))
}

pub async fn get_config(
    c: &Connection,
    ns: &str,
    key: &str,
    env: &str,
) -> Result<Option<(i64, EnvConfig)>, AppError> {
    let mut rows = c
        .query(
            "SELECT version, config FROM flag_configs WHERE namespace = ?1 AND flag_key = ?2 AND env = ?3",
            params![ns, key, env],
        )
        .await?;
    let Some(r) = rows.next().await? else {
        return Ok(None);
    };
    Ok(Some((r.get::<i64>(0)?, serde_json::from_str(&s(&r, 1)?)?)))
}

/// Compare-and-swap upsert. `expected`: Some(0) = must not exist, Some(n) = current version must be n, None = overwrite.
pub async fn save_config(
    c: &Connection,
    ns: &str,
    key: &str,
    env: &str,
    cfg: &EnvConfig,
    expected: Option<i64>,
) -> Result<i64, AppError> {
    let cur = get_config(c, ns, key, env).await?.map(|(v, _)| v);
    if let Some(e) = expected
        && cur.unwrap_or(0) != e
    {
        return Err(AppError::Conflict(format!(
            "version mismatch: current version is {}",
            cur.unwrap_or(0)
        )));
    }
    let next = cur.unwrap_or(0) + 1;
    let json = serde_json::to_string(cfg)?;
    let now = Utc::now().to_rfc3339();
    let n = match cur {
        Some(v) => {
            c.execute(
                "UPDATE flag_configs SET version = ?1, config = ?2, updated_at = ?3
                 WHERE namespace = ?4 AND flag_key = ?5 AND env = ?6 AND version = ?7",
                params![next, json, now, ns, key, env, v],
            )
            .await?
        }
        None => {
            c.execute(
                "INSERT INTO flag_configs(namespace, flag_key, env, version, config, updated_at) VALUES (?1,?2,?3,?4,?5,?6)",
                params![ns, key, env, next, json, now],
            )
            .await?
        }
    };
    if n == 0 {
        return Err(AppError::Conflict(
            "config changed concurrently, retry".into(),
        ));
    }
    Ok(next)
}

#[derive(Default)]
pub struct Target<'a> {
    pub ns: Option<&'a str>,
    pub flag: Option<&'a str>,
    pub env: Option<&'a str>,
}

pub async fn audit(
    c: &Connection,
    actor: &str,
    action: &str,
    t: Target<'_>,
    old: Option<&serde_json::Value>,
    new: Option<&serde_json::Value>,
) -> Result<(), AppError> {
    let (old, new) = (old.map(|v| v.to_string()), new.map(|v| v.to_string()));
    c.execute(
        "INSERT INTO audit_log(ts, actor, action, namespace, flag, env, old_value, new_value)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            Utc::now().to_rfc3339(),
            actor,
            action,
            nullable(t.ns),
            nullable(t.flag),
            nullable(t.env),
            nullable(old.as_deref()),
            nullable(new.as_deref())
        ],
    )
    .await?;
    Ok(())
}

/// One segment and its version (millisecond timestamp), or None.
pub async fn get_segment(
    c: &Connection,
    ns: &str,
    name: &str,
) -> Result<Option<(i64, Segment)>, AppError> {
    let mut r = c
        .query(
            "SELECT version, definition FROM segments WHERE namespace = ?1 AND name = ?2",
            params![ns, name],
        )
        .await?;
    match r.next().await? {
        Some(r) => Ok(Some((r.get::<i64>(0)?, serde_json::from_str(&s(&r, 1)?)?))),
        None => Ok(None),
    }
}
/// users.id of whoever created a flag. None when unknown (flags made before 0012, or by a key without an owner).
pub async fn flag_created_by(
    c: &Connection,
    ns: &str,
    key: &str,
) -> Result<Option<String>, AppError> {
    let mut rows = c
        .query(
            "SELECT created_by FROM flags WHERE namespace = ?1 AND flag_key = ?2",
            params![ns, key],
        )
        .await?;
    Ok(match rows.next().await? {
        Some(r) => opt(&r, 0),
        None => None,
    })
}

/// Records who last changed a flag's configs, for update notifications.
pub async fn touch_flag(
    c: &Connection,
    ns: &str,
    key: &str,
    by: Option<&str>,
) -> Result<(), AppError> {
    c.execute(
        "UPDATE flags SET updated_by = ?1 WHERE namespace = ?2 AND flag_key = ?3",
        params![by.map_or(Value::Null, |b| Value::Text(b.into())), ns, key],
    )
    .await?;
    Ok(())
}
