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
    Ok(get_config_full(c, ns, key, env)
        .await?
        .map(|(v, _, cfg)| (v, cfg)))
}

/// (version, rev, config). `version` is the flag's stable version tag (the same config has the same number in
/// every environment); `rev` counts writes to this row and orders concurrent updates and cache writes.
pub async fn get_config_full(
    c: &Connection,
    ns: &str,
    key: &str,
    env: &str,
) -> Result<Option<(i64, i64, EnvConfig)>, AppError> {
    let mut rows = c
        .query(
            "SELECT version, rev, config FROM flag_configs WHERE namespace = ?1 AND flag_key = ?2 AND env = ?3",
            params![ns, key, env],
        )
        .await?;
    let Some(r) = rows.next().await? else {
        return Ok(None);
    };
    Ok(Some((
        r.get::<i64>(0)?,
        r.get::<i64>(1)?,
        serde_json::from_str(&s(&r, 2)?)?,
    )))
}

/// The flag's version number for exactly this config: the existing one when any environment has ever had it,
/// otherwise the next number (the flag's highest + 1), which is recorded. Numbers are never reused or renumbered.
async fn version_of(
    c: &Connection,
    ns: &str,
    key: &str,
    json: &str,
    actor: &str,
    now: &str,
) -> Result<i64, AppError> {
    let mut r = c
        .query(
            "SELECT version FROM flag_versions WHERE namespace = ?1 AND flag_key = ?2 AND config = ?3",
            params![ns, key, json],
        )
        .await?;
    if let Some(row) = r.next().await? {
        return Ok(row.get::<i64>(0)?);
    }
    drop(r);
    let mut r = c
        .query(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM flag_versions WHERE namespace = ?1 AND flag_key = ?2",
            params![ns, key],
        )
        .await?;
    let next = r.next().await?.map_or(Ok(1), |row| row.get::<i64>(0))?;
    drop(r);
    c.execute(
        "INSERT INTO flag_versions(namespace, flag_key, version, config, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
        params![ns, key, next, json, actor, now],
    )
    .await?;
    Ok(next)
}

/// Compare-and-swap upsert. `expected`: Some(0) = must not exist, Some(n) = current version must be n, None = overwrite.
/// Returns (version, rev). Saving the config the environment already has changes nothing.
pub async fn save_config(
    c: &Connection,
    ns: &str,
    key: &str,
    env: &str,
    cfg: &EnvConfig,
    expected: Option<i64>,
    actor: &str,
) -> Result<(i64, i64), AppError> {
    let cur = get_config_full(c, ns, key, env).await?;
    if let Some(e) = expected
        && cur.as_ref().map_or(0, |(v, ..)| *v) != e
    {
        return Err(AppError::Conflict(format!(
            "version mismatch: current version is {}",
            cur.as_ref().map_or(0, |(v, ..)| *v)
        )));
    }
    if let Some((v, rev, old)) = &cur
        && old == cfg
    {
        return Ok((*v, *rev));
    }
    let json = serde_json::to_string(cfg)?;
    let now = Utc::now().to_rfc3339();
    let version = version_of(c, ns, key, &json, actor, &now).await?;
    let (rev, n) = match &cur {
        Some((_, rev, _)) => (
            rev + 1,
            c.execute(
                "UPDATE flag_configs SET version = ?1, rev = ?2, config = ?3, updated_at = ?4
                 WHERE namespace = ?5 AND flag_key = ?6 AND env = ?7 AND rev = ?8",
                params![version, rev + 1, json.as_str(), now.as_str(), ns, key, env, *rev],
            )
            .await?,
        ),
        None => (
            1,
            c.execute(
                "INSERT INTO flag_configs(namespace, flag_key, env, version, rev, config, updated_at) VALUES (?1,?2,?3,?4,1,?5,?6)",
                params![ns, key, env, version, json.as_str(), now.as_str()],
            )
            .await?,
        ),
    };
    if n == 0 {
        return Err(AppError::Conflict(
            "config changed concurrently, retry".into(),
        ));
    }
    c.execute(
        "INSERT INTO flag_env_versions(namespace, flag_key, env, version, applied_by, applied_at) VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(namespace, flag_key, env, version) DO UPDATE SET applied_by = excluded.applied_by, applied_at = excluded.applied_at",
        params![ns, key, env, version, actor, now.as_str()],
    )
    .await?;
    Ok((version, rev))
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

#[cfg(test)]
mod tests {
    use super::*;

    async fn setup() -> Connection {
        let db = libsql::Builder::new_local(":memory:")
            .build()
            .await
            .unwrap();
        let c = db.connect().unwrap();
        for sql in [
            include_str!("../init.sql"),
            include_str!("../migrations/0001_users_rbac.sql"),
            include_str!("../migrations/0021_flag_versions.sql"),
            include_str!("../migrations/0022_stable_versions.sql"),
        ] {
            c.execute_batch(sql).await.unwrap();
        }
        c.execute_batch(
            "INSERT INTO namespaces VALUES ('n','t'); INSERT INTO environments(name, created_at) VALUES ('dev','t'), ('uat','t');
             INSERT INTO flags(namespace, flag_key, kind, variants, created_at) VALUES ('n','f','multivariate','[]','t');",
        )
        .await
        .unwrap();
        c
    }
    fn cfg(variant: &str) -> EnvConfig {
        serde_json::from_value(
            serde_json::json!({ "strategy": { "type": "static", "variant": variant } }),
        )
        .unwrap()
    }
    async fn on(c: &Connection, env: &str) -> i64 {
        get_config(c, "n", "f", env).await.unwrap().unwrap().0
    }
    async fn versions_of(c: &Connection, env: &str) -> Vec<i64> {
        let mut r = c.query("SELECT version FROM flag_env_versions WHERE namespace='n' AND flag_key='f' AND env=?1 ORDER BY version", params![env]).await.unwrap();
        let mut v = vec![];
        while let Some(row) = r.next().await.unwrap() {
            v.push(row.get::<i64>(0).unwrap());
        }
        v
    }

    #[tokio::test]
    async fn a_config_has_one_version_number_in_every_environment() {
        let c = setup().await;
        let (a, b) = (cfg("a"), cfg("b"));
        // dev: a=1, b=2. uat gets b first (it is dev's v2, so it is v2 there too), then a
        assert_eq!(
            save_config(&c, "n", "f", "dev", &a, None, "u")
                .await
                .unwrap()
                .0,
            1
        );
        assert_eq!(
            save_config(&c, "n", "f", "dev", &b, None, "u")
                .await
                .unwrap()
                .0,
            2
        );
        assert_eq!(
            save_config(&c, "n", "f", "uat", &b, None, "u")
                .await
                .unwrap()
                .0,
            2
        );
        assert_eq!(
            save_config(&c, "n", "f", "uat", &a, None, "u")
                .await
                .unwrap()
                .0,
            1
        );
        // a config only uat has had is a new number, not uat's own counter
        assert_eq!(
            save_config(&c, "n", "f", "uat", &cfg("c"), None, "u")
                .await
                .unwrap()
                .0,
            3
        );
        // environments end up with different, overlapping sets
        assert_eq!(versions_of(&c, "dev").await, vec![1, 2]);
        assert_eq!(versions_of(&c, "uat").await, vec![1, 2, 3]);
        // going back to an old config re-uses its number, and saving what is already there changes nothing
        let (v, rev) = save_config(&c, "n", "f", "uat", &a, None, "u")
            .await
            .unwrap();
        assert_eq!((on(&c, "uat").await, v), (1, 1));
        assert_eq!(
            save_config(&c, "n", "f", "uat", &a, None, "u")
                .await
                .unwrap(),
            (1, rev)
        );
        // the write counter keeps rising even though the version went down
        assert!(rev > 3);
    }

    #[tokio::test]
    async fn migration_collapses_per_environment_numbers_into_flag_versions() {
        let db = libsql::Builder::new_local(":memory:")
            .build()
            .await
            .unwrap();
        let c = db.connect().unwrap();
        for sql in [
            include_str!("../init.sql"),
            include_str!("../migrations/0001_users_rbac.sql"),
            include_str!("../migrations/0021_flag_versions.sql"),
        ] {
            c.execute_batch(sql).await.unwrap();
        }
        // dev went through x, y, z (v1-v3); uat only through y (its own v1) then z (v2); uat's current is z
        c.execute_batch(
            "INSERT INTO namespaces VALUES ('n','t'); INSERT INTO environments(name, created_at) VALUES ('dev','t'), ('uat','t');
             INSERT INTO flags(namespace, flag_key, kind, variants, created_at) VALUES ('n','f','multivariate','[]','t');
             INSERT INTO flag_configs(namespace, flag_key, env, version, config, updated_at) VALUES ('n','f','dev',3,'Z','t3'), ('n','f','uat',2,'Z','t4');
             INSERT INTO flag_config_versions(namespace, flag_key, env, version, config, created_by, created_at, name) VALUES
               ('n','f','dev',1,'X','a','t1',NULL), ('n','f','dev',2,'Y','a','t2','golden'), ('n','f','dev',3,'Z','a','t3',NULL),
               ('n','f','uat',1,'Y','b','t3b',NULL), ('n','f','uat',2,'Z','b','t4',NULL);
             INSERT INTO flag_version_comments(namespace, flag_key, env, version, author, body, created_at) VALUES ('n','f','uat',1,'b','ok','t');",
        )
        .await
        .unwrap();
        c.execute_batch(include_str!("../migrations/0022_stable_versions.sql"))
            .await
            .unwrap();
        let one = |sql: &'static str| {
            let c = c.clone();
            async move {
                c.query(sql, ())
                    .await
                    .unwrap()
                    .next()
                    .await
                    .unwrap()
                    .unwrap()
                    .get::<String>(0)
                    .unwrap()
            }
        };
        // X=1, Y=2, Z=3 for the whole flag, and the name followed Y
        assert_eq!(one("SELECT group_concat(config || version) FROM (SELECT * FROM flag_versions ORDER BY version)").await, "X1,Y2,Z3");
        assert_eq!(
            one("SELECT name FROM flag_versions WHERE version = 2").await,
            "golden"
        );
        // both environments now name Z as 3; uat's history is Y, Z (2, 3)
        assert_eq!(
            one(
                "SELECT group_concat(env || version) FROM (SELECT * FROM flag_configs ORDER BY env)"
            )
            .await,
            "dev3,uat3"
        );
        assert_eq!(one("SELECT group_concat(version) FROM (SELECT version FROM flag_env_versions WHERE env = 'uat' ORDER BY version)").await, "2,3");
        // the old counters live on as rev, and the comment moved to Y's new number
        assert_eq!(
            one("SELECT group_concat(rev) FROM (SELECT rev FROM flag_configs ORDER BY env)").await,
            "3,2"
        );
        assert_eq!(
            one("SELECT CAST(version AS TEXT) FROM flag_version_comments").await,
            "2"
        );
    }
}
