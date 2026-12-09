//! Saved config versions of a flag in one environment: browse them, name them, comment on them and roll back.
//! Versions are numbered per flag, not per environment (see `db::save_config`): a config has one number, in every
//! environment that has had it. A rollback re-applies a version the environment has been on, so history is never
//! rewritten and the environment is simply on that number again. Rolling back needs Version Management
//! (`perms.version_envs`) in that environment, on top of the rules that already limit direct edits there.
use crate::{
    AppState,
    api::{R, bad, forbid_unless},
    approvals::{self, Entry},
    auth::authenticate,
    db::{self, Target},
    error::AppError,
    model::EnvConfig,
    notice::{self, Notice},
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{get, post, put},
};
use chrono::Utc;
use libsql::{TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};

type P = Path<(String, String, String)>;
const BASE: &str = "/v1/namespaces/:ns/flags/:key/envs/:env/versions";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(BASE, get(list))
        .route(&format!("{BASE}/:v"), get(one))
        .route(&format!("{BASE}/:v/name"), put(set_name))
        .route(&format!("{BASE}/:v/comments"), get(comments).post(comment))
        .route(&format!("{BASE}/:v/rollback"), post(rollback))
}

/// Versions are numbered per flag, so "v5" is the same config in every environment. An environment's history is
/// the versions it has been on; the same version can sit in several environments.
async fn list(State(s): State<AppState>, h: HeaderMap, Path((ns, key, env)): P) -> R {
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_read(&ns, Some(&env)))?;
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            "SELECT v.version, v.name, v.created_by, v.created_at, e.applied_by, e.applied_at,
                    (SELECT COUNT(*) FROM flag_version_comments m WHERE m.namespace = v.namespace AND m.flag_key = v.flag_key AND m.version = v.version),
                    (SELECT group_concat(o.env) FROM flag_env_versions o WHERE o.namespace = v.namespace AND o.flag_key = v.flag_key AND o.version = v.version AND o.env <> e.env)
             FROM flag_env_versions e JOIN flag_versions v ON v.namespace = e.namespace AND v.flag_key = e.flag_key AND v.version = e.version
             WHERE e.namespace = ?1 AND e.flag_key = ?2 AND e.env = ?3
             ORDER BY v.version DESC LIMIT 200",
            params![ns.as_str(), key.as_str(), env.as_str()],
        )
        .await?;
    let current = db::get_config(&c, &ns, &key, &env).await?.map(|(v, _)| v);
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        let version: i64 = r.get(0)?;
        out.push(json!({
            "version": version, "name": db::opt(&r, 1), "created_by": db::opt(&r, 2), "created_at": db::s(&r, 3)?,
            "applied_by": db::opt(&r, 4), "applied_at": db::s(&r, 5)?, "comments": r.get::<i64>(6)?,
            "also_in": db::opt(&r, 7).map(|e| e.split(',').map(String::from).collect::<Vec<_>>()).unwrap_or_default(),
            "current": Some(version) == current,
        }));
    }
    Ok(Json(
        json!({ "versions": out, "current": current, "can_roll_back": p.can_roll_back(&ns, &env), "needs_approval": required_approvals(&c, &p, &env).await? > 0 }),
    ))
}

/// A version this environment has been on: (number, config, name). Other environments' versions are not reachable here.
async fn snapshot(
    c: &libsql::Connection,
    ns: &str,
    key: &str,
    env: &str,
    v: &str,
) -> Result<(i64, EnvConfig, Option<String>), AppError> {
    let v: i64 = v.parse().map_err(|_| bad("version must be a number"))?;
    let mut r = c
        .query(
            "SELECT v.config, v.name FROM flag_versions v JOIN flag_env_versions e ON e.namespace = v.namespace AND e.flag_key = v.flag_key AND e.version = v.version
             WHERE v.namespace = ?1 AND v.flag_key = ?2 AND e.env = ?3 AND v.version = ?4",
            params![ns, key, env, v],
        )
        .await?;
    let row = r.next().await?.ok_or_else(|| {
        AppError::NotFound("this environment has never been on that version".into())
    })?;
    Ok((v, serde_json::from_str(&db::s(&row, 0)?)?, db::opt(&row, 1)))
}

async fn one(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key, env, v)): Path<(String, String, String, String)>,
) -> R {
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_read(&ns, Some(&env)))?;
    let c = db::connect(&s.db).await?;
    let (version, config, name) = snapshot(&c, &ns, &key, &env, &v).await?;
    Ok(Json(
        json!({ "version": version, "name": name, "config": config }),
    ))
}

#[derive(Deserialize)]
struct NameBody {
    name: Option<String>,
}

async fn set_name(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key, env, v)): Path<(String, String, String, String)>,
    Json(b): Json<NameBody>,
) -> R {
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_write(&ns, Some(&env)))?;
    let name = b
        .name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty());
    if name.as_ref().is_some_and(|n| n.chars().count() > 64) {
        return Err(bad("a version name is at most 64 characters"));
    }
    let c = db::connect(&s.db).await?;
    let (version, _, before) = snapshot(&c, &ns, &key, &env, &v).await?;
    c.execute(
        "UPDATE flag_versions SET name = ?1 WHERE namespace = ?2 AND flag_key = ?3 AND version = ?4",
        params![name.clone().map_or(libsql::Value::Null, libsql::Value::Text), ns.as_str(), key.as_str(), version],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "config.version.name",
        Target {
            ns: Some(&ns),
            flag: Some(&key),
            env: Some(&env),
        },
        Some(&json!({ "version": version, "name": before })),
        Some(&json!({ "version": version, "name": name })),
    )
    .await?;
    Ok(Json(json!({ "version": version, "name": name })))
}

async fn comments(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key, env, v)): Path<(String, String, String, String)>,
) -> R {
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_read(&ns, Some(&env)))?;
    let c = db::connect(&s.db).await?;
    let (version, ..) = snapshot(&c, &ns, &key, &env, &v).await?;
    let mut rows = c
        .query(
            "SELECT id, author, body, created_at FROM flag_version_comments WHERE namespace = ?1 AND flag_key = ?2 AND version = ?3 ORDER BY id",
            params![ns.as_str(), key.as_str(), version],
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(json!({ "id": r.get::<i64>(0)?, "author": db::s(&r, 1)?, "body": db::s(&r, 2)?, "created_at": db::s(&r, 3)? }));
    }
    Ok(Json(Value::Array(out)))
}

#[derive(Deserialize)]
struct CommentBody {
    body: String,
}

async fn comment(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key, env, v)): Path<(String, String, String, String)>,
    Json(b): Json<CommentBody>,
) -> R {
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_read(&ns, Some(&env)))?;
    let body = b.body.trim();
    if body.is_empty() || body.chars().count() > 2000 {
        return Err(bad("a comment is 1-2000 characters"));
    }
    let c = db::connect(&s.db).await?;
    let (version, ..) = snapshot(&c, &ns, &key, &env, &v).await?;
    c.execute(
        "INSERT INTO flag_version_comments(namespace, flag_key, env, version, author, body, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![ns.as_str(), key.as_str(), env.as_str(), version, p.actor.as_str(), body, Utc::now().to_rfc3339()],
    )
    .await?;
    Ok(Json(json!({ "version": version })))
}

#[derive(Deserialize)]
struct RollbackBody {
    /// The version the environment is on now; the rollback is refused if it moved meanwhile.
    if_version: Option<i64>,
    /// Required when the environment needs approval; otherwise optional and kept in the audit log.
    reason: Option<String>,
}

/// Approvals the environment's policy (and the caller's own requirement) demands for a change to it.
async fn required_approvals(
    c: &libsql::Connection,
    p: &crate::auth::Principal,
    env: &str,
) -> Result<i64, AppError> {
    Ok(db::env_required(c, env)
        .await?
        .max(i64::from(p.needs_approval(env))))
}

/// Applies a rollback directly, or, where `env` needs approval, files it as a request that approvers decide like a
/// promotion (`from == to` marks it as a rollback). Direct edits being closed does not stop a rollback: it is
/// held to the same approval rule a promotion into the environment would be.
async fn rollback(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key, env, v)): Path<(String, String, String, String)>,
    Json(b): Json<RollbackBody>,
) -> R {
    let p = authenticate(&s, &h).await?;
    if !p.can_roll_back(&ns, &env) || !p.can_write(&ns, Some(&env)) {
        return Err(AppError::Denied(format!(
            "rolling back '{env}' needs Version Management there"
        )));
    }
    let c = db::connect(&s.db).await?;
    let flag = s
        .cache
        .flag(&s.db, &ns, &key)
        .await?
        .ok_or_else(|| AppError::NotFound("flag not found".into()))?;
    let (version, config, _) = snapshot(&c, &ns, &key, &env, &v).await?;
    // the flag's variants or segments may have changed since: an old config must still be valid today
    config.validate(&flag).map_err(|e| {
        AppError::BadRequest(format!("version {version} no longer fits this flag: {e}"))
    })?;
    crate::segments::check_refs(&c, &ns, &config).await?;
    crate::geo::check_refs(&c, &config).await?;
    let required = required_approvals(&c, &p, &env).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    let before = db::get_config(&tx, &ns, &key, &env).await?;
    if before.as_ref().is_some_and(|(cur, _)| *cur == version) {
        return Err(bad(&format!("{env} is already on version {version}")));
    }
    if required > 0 {
        let reason = approvals::clean_reason(
            b.reason.as_deref(),
            "a reason is required to request approval",
        )?;
        if let Some(e) = b.if_version
            && before.as_ref().map_or(0, |(cur, _)| *cur) != e
        {
            return Err(AppError::Conflict(
                "the environment changed since you opened this version".into(),
            ));
        }
        let entry = Entry {
            flag: key.clone(),
            expected_version: before.as_ref().map_or(0, |(cur, _)| *cur),
            config,
            rollback_to: Some(version),
        };
        let id = approvals::create(&tx, &ns, &env, &env, &[entry], &p, &reason, required).await?;
        tx.commit().await?;
        let a = notice::Approval {
            id: id.clone(),
            ns,
            from: env.clone(),
            to: env,
            flags: vec![key],
            reason,
            by: p.actor.clone(),
            requester_id: p.owner_id.clone(),
            outcome: "",
            rollback_to: Some(version),
        };
        notice::send(&s, &c, Notice::RollbackRequested(a)).await;
        return Ok(Json(
            json!({ "pending_approval": id, "required_approvals": required, "rolled_back_to": version }),
        ));
    }
    let reason = b
        .reason
        .as_deref()
        .map(str::trim)
        .unwrap_or_default()
        .to_string();
    let (new, rev) = db::save_config(&tx, &ns, &key, &env, &config, b.if_version, &p.actor).await?;
    db::audit(
        &tx,
        &p.actor,
        "config.rollback",
        Target {
            ns: Some(&ns),
            flag: Some(&key),
            env: Some(&env),
        },
        Some(&json!(before.map(|(_, cfg)| cfg))),
        Some(
            &json!({ "config": config, "from_version": version, "version": new, "reason": reason }),
        ),
    )
    .await?;
    db::touch_flag(&tx, &ns, &key, p.owner_id.as_deref()).await?;
    tx.commit().await?;
    s.cache.put_config(&ns, &key, &env, new, rev, &config).await;
    let created_by = db::flag_created_by(&c, &ns, &key).await.ok().flatten();
    notice::send(
        &s,
        &c,
        Notice::RollbackApplied(notice::Rollback {
            ns,
            key,
            env,
            restored: version,
            version: new,
            reason,
            by: p.actor.clone(),
            by_id: p.owner_id.clone(),
            created_by,
        }),
    )
    .await;
    Ok(Json(json!({ "version": new, "rolled_back_to": version })))
}
