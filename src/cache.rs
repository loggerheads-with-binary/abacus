//! Optional Redis write-through cache for flag definitions and per-environment configs (the hot read path).
//!
//! libSQL stays the source of truth. Reads try Redis first and fill it on a miss; every successful write
//! stores the new value right after its transaction commits. Any Redis error is logged and ignored (the
//! request falls back to the database), and every entry expires after `ABACUS_CACHE_TTL_SECS`, which bounds
//! staleness if a cache write is ever lost. Configs carry their version and are only overwritten by a newer
//! one, so a slow reader can never put an older config on top of a fresh write.

use crate::{db, error::AppError, model::*};
use libsql::Database;
use redis::{AsyncCommands, Script, aio::ConnectionManager};
use std::{future::Future, time::Duration};

#[derive(serde::Deserialize)]
struct Cached {
    v: i64,
    c: EnvConfig,
}

const SET_IF_NEWER: &str = r#"
local cur = redis.call('GET', KEYS[1])
if cur then
  local v = tonumber(string.match(cur, '^(%d+)|'))
  if v and v >= tonumber(ARGV[1]) then return 0 end
end
redis.call('SET', KEYS[1], ARGV[1] .. '|' .. ARGV[2], 'EX', ARGV[3])
return 1
"#;

#[derive(Clone)]
pub struct Cache {
    conn: Option<ConnectionManager>,
    ttl: u64,
}

fn flag_key(ns: &str, key: &str) -> String {
    format!("abacus:flag:{ns}:{key}")
}
fn cfg_key(ns: &str, key: &str, env: &str) -> String {
    format!("abacus:cfg:{ns}:{key}:{env}")
}

fn seg_key(ns: &str, name: &str) -> String {
    format!("abacus:seg:{ns}:{name}")
}
impl Cache {
    pub fn disabled() -> Self {
        Self { conn: None, ttl: 0 }
    }

    /// Connects once at startup (the manager reconnects on its own afterwards).
    pub async fn connect(url: &str, ttl: u64) -> Result<Self, redis::RedisError> {
        // ConnectionManager retries forever on an unreachable server, so bound the first connect
        let client = redis::Client::open(url)?;
        let conn = tokio::time::timeout(Duration::from_secs(5), ConnectionManager::new(client))
            .await
            .map_err(|_| {
                redis::RedisError::from((redis::ErrorKind::IoError, "timed out connecting"))
            })??;
        Ok(Self {
            conn: Some(conn),
            ttl,
        })
    }

    pub fn enabled(&self) -> bool {
        self.conn.is_some()
    }

    /// Runs a Redis call with a short deadline: when Redis is down the connection manager keeps retrying,
    /// and a request must not wait for that. Errors and timeouts both mean "skip the cache".
    async fn guard<T>(
        what: &str,
        f: impl Future<Output = Result<T, redis::RedisError>>,
    ) -> Option<T> {
        match tokio::time::timeout(Duration::from_millis(250), f).await {
            Ok(Ok(v)) => Some(v),
            Ok(Err(e)) => {
                tracing::warn!(error = %e, "redis {what} failed, falling back to the database");
                None
            }
            Err(_) => {
                tracing::warn!("redis {what} timed out, falling back to the database");
                None
            }
        }
    }

    /// Stored values are `<version>|<json>`; flags use version 1 because they never change.
    async fn get_raw(&self, k: &str) -> Option<(i64, String)> {
        let mut c = self.conn.clone()?;
        let raw: Option<String> = Self::guard("get", c.get(k)).await?;
        let raw = raw?;
        let (v, json) = raw.split_once('|')?;
        Some((v.parse().ok()?, json.to_string()))
    }

    async fn set_raw(&self, k: &str, version: i64, json: &str) {
        let Some(mut c) = self.conn.clone() else {
            return;
        };
        let script = Script::new(SET_IF_NEWER);
        let mut inv = script.key(k);
        let inv = inv.arg(version).arg(json).arg(self.ttl);
        if Self::guard("set", inv.invoke_async::<i64>(&mut c))
            .await
            .is_none()
        {
            // couldn't write the new value: make sure an old one cannot be served
            Self::guard("del", c.del::<_, i64>(k)).await;
        }
    }

    // ----- reads (read-through) -----

    pub async fn flag(&self, db: &Database, ns: &str, key: &str) -> Result<Option<Flag>, AppError> {
        if let Some((_, j)) = self.get_raw(&flag_key(ns, key)).await
            && let Ok(f) = serde_json::from_str(&j)
        {
            return Ok(Some(f));
        }
        let f = db::get_flag(&db::connect(db).await?, ns, key).await?;
        if let Some(f) = &f {
            self.put_flag(f).await;
        }
        Ok(f)
    }

    pub async fn config(
        &self,
        db: &Database,
        ns: &str,
        key: &str,
        env: &str,
    ) -> Result<Option<(i64, EnvConfig)>, AppError> {
        // stored as {"v": version tag, "c": config}; the ordering key beside it is the row's `rev`
        if let Some((_, j)) = self.get_raw(&cfg_key(ns, key, env)).await
            && let Ok(w) = serde_json::from_str::<Cached>(&j)
        {
            return Ok(Some((w.v, w.c)));
        }
        let r = db::get_config_full(&db::connect(db).await?, ns, key, env).await?;
        if let Some((v, rev, cfg)) = &r {
            self.put_config(ns, key, env, *v, *rev, cfg).await;
        }
        Ok(r.map(|(v, _, cfg)| (v, cfg)))
    }

    pub async fn segment(
        &self,
        db: &Database,
        ns: &str,
        name: &str,
    ) -> Result<Option<Segment>, AppError> {
        if let Some((_, j)) = self.get_raw(&seg_key(ns, name)).await
            && let Ok(seg) = serde_json::from_str(&j)
        {
            return Ok(Some(seg));
        }
        let r = db::get_segment(&db::connect(db).await?, ns, name).await?;
        if let Some((v, seg)) = &r {
            self.put_segment(ns, name, *v, seg).await;
        }
        Ok(r.map(|(_, seg)| seg))
    }
    // ----- writes (call after the database commit) -----
    pub async fn put_segment(&self, ns: &str, name: &str, version: i64, seg: &Segment) {
        if self.enabled()
            && let Ok(j) = serde_json::to_string(seg)
        {
            self.set_raw(&seg_key(ns, name), version, &j).await;
        }
    }
    pub async fn drop_segment(&self, ns: &str, name: &str) {
        if let Some(mut c) = self.conn.clone() {
            Self::guard("del", c.del::<_, i64>(seg_key(ns, name))).await;
        }
    }

    pub async fn put_flag(&self, f: &Flag) {
        if self.enabled()
            && let Ok(j) = serde_json::to_string(f)
        {
            self.set_raw(&flag_key(&f.namespace, &f.key), 1, &j).await;
        }
    }

    pub async fn put_config(
        &self,
        ns: &str,
        key: &str,
        env: &str,
        version: i64,
        rev: i64,
        cfg: &EnvConfig,
    ) {
        if self.enabled()
            && let Ok(j) = serde_json::to_string(&serde_json::json!({ "v": version, "c": cfg }))
        {
            self.set_raw(&cfg_key(ns, key, env), rev, &j).await;
        }
    }

    /// A deleted flag takes its configs (every environment) with it.
    pub async fn drop_flag(&self, ns: &str, key: &str) {
        let Some(mut c) = self.conn.clone() else {
            return;
        };
        let mut keys = vec![flag_key(ns, key)];
        let mut cur = 0u64;
        loop {
            let Some((next, batch)) = Self::guard(
                "scan",
                redis::cmd("SCAN")
                    .arg(cur)
                    .arg("MATCH")
                    .arg(cfg_key(ns, key, "*"))
                    .arg("COUNT")
                    .arg(500)
                    .query_async::<(u64, Vec<String>)>(&mut c),
            )
            .await
            else {
                break;
            };
            keys.extend(batch);
            cur = next;
            if cur == 0 {
                break;
            }
        }
        Self::guard("del", c.del::<_, i64>(keys)).await;
    }
}

pub fn ttl_from_env() -> u64 {
    std::env::var("ABACUS_CACHE_TTL_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300)
}
