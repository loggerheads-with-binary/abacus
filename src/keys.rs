//! API keys minted by logged-in users. A key can never exceed its creator's permissions and inherits
//! their approval requirements. Keys cannot mint keys (except generator keys, which mint short-lived
//! access keys), manage users or decide approvals.
//!
//! Kinds: `user` (acts as its creator, live), `service`, `client` (evaluates tagged flags only),
//! `generator` (refresh-token style: only calls POST /v1/access-tokens), `access` (minted, short-lived).
use crate::{
    AppState,
    api::{R, bad},
    auth::*,
    db::{self, Target},
    error::AppError,
    notice::{self, ApiKey, Notice},
    tags,
    users::check_list,
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::HeaderMap,
    routing::{delete, get, post},
};
use chrono::{DateTime, Duration, Months, Utc};
use libsql::{Value, params};
use serde::Deserialize;
use serde_json::json;
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/keys", post(create_key).get(list_keys))
        .route("/v1/keys/:id", delete(delete_key).patch(update_key))
        .route("/v1/keys/:id/revoke", post(revoke_key))
        .route("/v1/access-tokens", post(mint_access_key))
        .route("/v1/access-keys", get(list_access_keys))
        .route("/v1/access-keys/:id/revoke", post(revoke_access_key))
}
/// Longest life of a user key.
const USER_KEY_MONTHS: u32 = 3;
const ACCESS_TTL_MAX: i64 = 3600;
const MAX_IPS: usize = 50;
#[derive(Deserialize)]
struct NewKey {
    name: String,
    /// user | service (default) | client | generator
    kind: Option<String>,
    /// false (default) = read-only: evaluate and view. Service / generator keys.
    #[serde(default)]
    write: bool,
    /// Service / generator keys. User keys take the creator's access; client keys the default namespace.
    #[serde(default)]
    namespaces: Vec<String>,
    /// Defaults to the creator's own environments.
    environments: Option<Vec<String>>,
    /// Where `write` applies; omitted = same as `namespaces` / `environments`.
    edit_namespaces: Option<Vec<String>>,
    edit_environments: Option<Vec<String>>,
    /// RFC 3339. Required for user keys (at most 3 months out), optional otherwise.
    expires_at: Option<String>,
    /// Used by /v1/evaluate when the call names none. Required for client keys.
    default_namespace: Option<String>,
    default_environment: Option<String>,
    /// Client keys: flags carrying any of these tags can be read, default `["frontend"]`. Service and generator keys: optional limit on /v1/evaluate, empty = any flag. Not for user keys.
    tags: Option<Vec<String>>,
    /// Addresses or CIDRs the key may be used from. Empty = anywhere.
    #[serde(default)]
    allowed_ips: Vec<String>,
}
fn prefix(kind: &str) -> &'static str {
    match kind {
        "user" => "abu_",
        "client" => "abc_",
        "generator" => "abg_",
        _ => "abk_",
    }
}
/// Parses and checks an expiry for `kind`. Returns the stored form.
fn check_expiry(kind: &str, raw: Option<&str>) -> Result<Option<String>, AppError> {
    let Some(raw) = raw else {
        return if kind == "user" {
            Err(bad("user keys need expires_at (at most 3 months from now)"))
        } else {
            Ok(None)
        };
    };
    let t = DateTime::parse_from_rfc3339(raw)
        .map_err(|_| bad("expires_at must be an RFC 3339 timestamp"))?
        .with_timezone(&Utc);
    let now = Utc::now();
    if t <= now {
        return Err(bad("expires_at must be in the future"));
    }
    if kind == "user" && t > now + Months::new(USER_KEY_MONTHS) {
        return Err(bad("user keys expire within 3 months at most"));
    }
    Ok(Some(ts(t)))
}
fn check_ips(list: &[String]) -> Result<Vec<String>, AppError> {
    if list.len() > MAX_IPS {
        return Err(bad(&format!("allowed_ips takes at most {MAX_IPS} entries")));
    }
    list.iter()
        .map(|x| {
            parse_net(x)
                .map(|_| x.trim().to_string())
                .ok_or_else(|| bad(&format!("allowed_ips: '{x}' is not an IP address or CIDR")))
        })
        .collect()
}
fn opt(x: &Option<String>) -> Value {
    x.clone().map_or(Value::Null, Value::Text)
}
async fn create_key(State(s): State<AppState>, h: HeaderMap, Json(b): Json<NewKey>) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    if b.name.trim().is_empty() || b.name.len() > 64 {
        return Err(bad("name must be 1-64 characters"));
    }
    let kind = b.kind.as_deref().unwrap_or("service");
    if !["user", "service", "client", "generator"].contains(&kind) {
        return Err(bad("kind must be user, service, client or generator"));
    }
    let expires_at = check_expiry(kind, b.expires_at.as_deref())?;
    let allowed_ips = check_ips(&b.allowed_ips)?;
    let c = db::connect(&s.db).await?;
    let (def_ns, def_env) = (b.default_namespace.clone(), b.default_environment.clone());
    if def_ns.as_deref().is_none_or(|x| x.trim().is_empty())
        || def_env.as_deref().is_none_or(|x| x.trim().is_empty())
    {
        return Err(bad(
            "default_namespace and default_environment are required",
        ));
    }
    if kind == "user" && b.tags.as_ref().is_some_and(|t| !t.is_empty()) {
        return Err(bad("user keys cannot have tags"));
    }
    let mut key_tags = vec![];
    let perms = match kind {
        // acts as its creator; the stored copy is informational, authenticate reads the user live
        "user" => Perms {
            add_users: false,
            delete_users: false,
            approve: false,
            ..p.perms.clone()
        },
        "client" => {
            let (Some(ns), Some(env)) = (&def_ns, &def_env) else {
                return Err(bad(
                    "client keys need default_namespace and default_environment",
                ));
            };
            if !p.can_read(ns, Some(env)) {
                return Err(AppError::Denied(
                    "an API key cannot have more access than you do".into(),
                ));
            }
            key_tags = tags::clean(&b.tags.clone().unwrap_or_else(|| vec!["frontend".into()]))?;
            if key_tags.is_empty() {
                return Err(bad("client keys need at least one tag"));
            }
            Perms {
                namespaces: vec![ns.clone()],
                environments: vec![env.clone()],
                // read-only, so these are never consulted; empty keeps the stored row honest
                edit_namespaces: vec![],
                edit_environments: vec![],
                ..Default::default()
            }
        }
        _ => {
            let environments = b
                .environments
                .clone()
                .unwrap_or_else(|| p.perms.environments.clone());
            if b.namespaces.is_empty() || environments.is_empty() {
                return Err(bad("namespaces and environments must not be empty"));
            }
            check_list("namespaces", &b.namespaces)?;
            check_list("environments", &environments)?;
            let edit_namespaces = b
                .edit_namespaces
                .clone()
                .unwrap_or_else(|| b.namespaces.clone());
            let edit_environments = b
                .edit_environments
                .clone()
                .unwrap_or_else(|| environments.clone());
            check_list("edit_namespaces", &edit_namespaces)?;
            check_list("edit_environments", &edit_environments)?;
            // service and generator keys: optional; empty = any flag (access keys copy it)
            key_tags = tags::clean(&b.tags.clone().unwrap_or_default())?;
            Perms {
                namespaces: b.namespaces.clone(),
                environments,
                edit_namespaces,
                edit_environments,
                write: b.write,
                approval_envs: p.perms.approval_envs.clone(),
                add_users: false,
                delete_users: false,
                approve: false,
                version_envs: vec![],
            }
        }
    };
    if !perms.is_subset_of(&p.perms) {
        return Err(AppError::Denied(
            "an API key cannot have more access than you do".into(),
        ));
    }
    // defaults must sit inside the key's own scope and exist
    if let Some(n) = &def_ns {
        if !covers(&perms.namespaces, n) {
            return Err(bad("default_namespace is outside the key's namespaces"));
        }
        if !db::exists(&c, "namespaces", n).await? {
            return Err(bad(&format!("namespace '{n}' does not exist")));
        }
    }
    if let Some(e) = &def_env {
        if !covers(&perms.environments, e) {
            return Err(bad("default_environment is outside the key's environments"));
        }
        if !db::exists(&c, "environments", e).await? {
            return Err(bad(&format!("environment '{e}' does not exist")));
        }
    }
    let (id, token) = (uuid::Uuid::new_v4().to_string(), new_token(prefix(kind)));
    c.execute(
        "INSERT INTO api_keys(id, name, key_hash, role, namespaces, environments, approval_envs, created_by, created_at, edit_namespaces, edit_environments, kind, expires_at, default_namespace, default_environment, tags, allowed_ips)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
        params![
            id.as_str(),
            b.name.as_str(),
            sha_hex(&token),
            if perms.write { "write" } else { "read" },
            serde_json::to_string(&perms.namespaces)?,
            serde_json::to_string(&perms.environments)?,
            serde_json::to_string(&perms.approval_envs)?,
            me.id.as_str(),
            now_ms(),
            serde_json::to_string(&perms.edit_namespaces)?,
            serde_json::to_string(&perms.edit_environments)?,
            kind,
            opt(&expires_at),
            opt(&def_ns),
            opt(&def_env),
            serde_json::to_string(&key_tags)?,
            serde_json::to_string(&allowed_ips)?
        ],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "key.create",
        Target::default(),
        None,
        Some(&json!({ "id": id, "name": b.name, "kind": kind, "expires_at": expires_at, "allowed_ips": allowed_ips, "permissions": perms })),
    )
    .await?;
    changed(&s, &c, &p, b.name.clone(), "created", Some(me.id.clone())).await;
    // the token is shown exactly once; only its hash is stored
    Ok(Json(json!({
        "id": id, "name": b.name, "kind": kind, "token": token, "expires_at": expires_at,
        "default_namespace": def_ns, "default_environment": def_env, "tags": key_tags,
        "allowed_ips": allowed_ips, "permissions": perms,
    })))
}
async fn changed(
    s: &AppState,
    c: &libsql::Connection,
    p: &Principal,
    name: String,
    action: &'static str,
    owner_id: Option<String>,
) {
    notice::send(
        s,
        c,
        Notice::ApiKeyChanged(ApiKey {
            name,
            action,
            by: p.actor.clone(),
            owner_id,
        }),
    )
    .await;
}
#[derive(Deserialize, Default)]
struct ListQ {
    /// service | user | client | generator; absent = any
    kind: Option<String>,
    /// active (default) | expired | revoked | all
    status: Option<String>,
    /// case-insensitive match on name, owner, namespaces and environments
    q: Option<String>,
    /// created | -created (default) | name | -name | expires | -expires (never-expiring keys last, or first when reversed)
    sort: Option<String>,
    page: Option<i64>,
    per_page: Option<i64>,
}
async fn list_keys(State(s): State<AppState>, h: HeaderMap, Query(f): Query<ListQ>) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    let kind = f.kind.unwrap_or_default();
    if !["", "service", "user", "client", "generator"].contains(&kind.as_str()) {
        return Err(bad("kind must be service, user, client or generator"));
    }
    let status = f.status.unwrap_or_else(|| "active".into());
    if !["active", "expired", "revoked", "all"].contains(&status.as_str()) {
        return Err(bad("status must be active, expired, revoked or all"));
    }
    // LIKE wildcards in the search text are matched literally
    let pat = crate::paging::like(&f.q.unwrap_or_default());
    let order = match f.sort.as_deref().unwrap_or("-created") {
        "created" => "k.created_at ASC",
        "-created" => "k.created_at DESC",
        "name" => "lower(k.name) ASC, k.created_at DESC",
        "-name" => "lower(k.name) DESC, k.created_at DESC",
        "expires" => "k.expires_at IS NULL, k.expires_at ASC, k.created_at DESC",
        "-expires" => "k.expires_at IS NULL DESC, k.expires_at DESC, k.created_at DESC",
        _ => {
            return Err(bad(
                "sort must be created, name or expires, optionally prefixed with -",
            ));
        }
    };
    let paging = crate::paging::Paging::new(f.page, f.per_page);
    let c = db::connect(&s.db).await?;
    // admins see every key, everyone else the keys they created. Minted access keys are not listed.
    let now = now_ms();
    let filter = "FROM api_keys k LEFT JOIN users u ON u.id = k.created_by
             WHERE k.kind != 'access' AND (?1 OR k.created_by = ?2)
               AND (?3 = '' OR k.kind = ?3)
               AND (?4 = 'all'
                    OR (?4 = 'revoked' AND k.revoked = 1)
                    OR (?4 = 'expired' AND k.revoked = 0 AND k.expires_at IS NOT NULL AND k.expires_at <= ?5)
                    OR (?4 = 'active' AND k.revoked = 0 AND (k.expires_at IS NULL OR k.expires_at > ?5)))
               AND lower(k.name || ' ' || coalesce(u.username, '') || ' ' || k.namespaces || ' ' || k.environments) LIKE ?6 ESCAPE '\\'";
    let args = || {
        params![
            p.admin as i64,
            me.id.as_str(),
            kind.as_str(),
            status.as_str(),
            now.clone(),
            pat.as_str()
        ]
    };
    let mut total = 0;
    if paging.is_some() {
        let mut r = c
            .query(&format!("SELECT COUNT(*) {filter}"), args())
            .await?;
        total = r.next().await?.map_or(Ok(0), |r| r.get::<i64>(0))?;
    }
    let page_sql = paging.map_or(String::new(), |pg| {
        format!(" LIMIT {} OFFSET {}", pg.per_page, pg.offset())
    });
    let mut rows = c
        .query(
            &format!(
                "SELECT k.id, k.name, k.role, k.namespaces, k.environments, k.approval_envs, k.revoked, k.created_at, u.username, k.edit_namespaces, k.edit_environments,
                        k.kind, k.expires_at, k.default_namespace, k.default_environment, k.tags, k.allowed_ips
                 {filter} ORDER BY {order}{page_sql}"
            ),
            args(),
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        let expires_at = db::opt(&r, 12);
        out.push(json!({
            "id": db::s(&r, 0)?, "name": db::s(&r, 1)?, "role": db::s(&r, 2)?,
            "namespaces": serde_json::from_str::<serde_json::Value>(&db::s(&r, 3)?)?,
            "environments": serde_json::from_str::<serde_json::Value>(&db::s(&r, 4)?)?,
            "approval_envs": serde_json::from_str::<serde_json::Value>(&db::s(&r, 5)?)?,
            "edit_namespaces": serde_json::from_str::<serde_json::Value>(&db::s(&r, 9)?)?,
            "edit_environments": serde_json::from_str::<serde_json::Value>(&db::s(&r, 10)?)?,
            "revoked": r.get::<i64>(6)? != 0, "created_at": db::s(&r, 7)?, "created_by": db::opt(&r, 8),
            "kind": db::s(&r, 11)?, "expired": expires_at.as_ref().is_some_and(|e| *e <= now), "expires_at": expires_at,
            "default_namespace": db::opt(&r, 13), "default_environment": db::opt(&r, 14),
            "tags": serde_json::from_str::<serde_json::Value>(&db::s(&r, 15)?)?,
            "allowed_ips": serde_json::from_str::<serde_json::Value>(&db::s(&r, 16)?)?,
        }));
    }
    Ok(Json(match paging {
        Some(pg) => pg.envelope(out, total),
        None => json!(out),
    }))
}
/// (name, owner, kind) of a key the caller may manage: their own, or any for admins. Minted access keys are not manageable.
async fn managed(
    c: &libsql::Connection,
    p: &Principal,
    id: &str,
) -> Result<(String, Option<String>, String), AppError> {
    let me = p.user()?;
    let mut rows = c
        .query(
            "SELECT name, created_by, kind FROM api_keys WHERE id = ?1 AND kind != 'access' AND (?2 OR created_by = ?3)",
            params![id, p.admin as i64, me.id.as_str()],
        )
        .await?;
    let Some(r) = rows.next().await? else {
        return Err(AppError::NotFound("key not found".into()));
    };
    Ok((db::s(&r, 0)?, db::opt(&r, 1), db::s(&r, 2)?))
}
#[derive(Deserialize)]
struct UpdateKey {
    /// New expiry, RFC 3339 (user keys: at most 3 months from now).
    expires_at: Option<String>,
    allowed_ips: Option<Vec<String>>,
    /// Same rules as at creation: client keys need at least one, user keys none.
    tags: Option<Vec<String>>,
}
async fn update_key(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(b): Json<UpdateKey>,
) -> R {
    let p = authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let (name, owner, kind) = managed(&c, &p, &id).await?;
    if b.expires_at.is_none() && b.allowed_ips.is_none() && b.tags.is_none() {
        return Err(bad(
            "nothing to change: send expires_at, allowed_ips and / or tags",
        ));
    }
    let new_tags = match &b.tags {
        Some(t) => {
            let t = tags::clean(t)?;
            if kind == "client" && t.is_empty() {
                return Err(bad("client keys need at least one tag"));
            }
            if kind == "user" && !t.is_empty() {
                return Err(bad("user keys cannot have tags"));
            }
            Some(t)
        }
        None => None,
    };
    if let Some(e) = &b.expires_at {
        let e = check_expiry(&kind, Some(e))?;
        c.execute(
            "UPDATE api_keys SET expires_at = ?1 WHERE id = ?2",
            params![opt(&e), id.as_str()],
        )
        .await?;
    }
    if let Some(l) = &b.allowed_ips {
        c.execute(
            "UPDATE api_keys SET allowed_ips = ?1 WHERE id = ?2",
            params![serde_json::to_string(&check_ips(l)?)?, id.as_str()],
        )
        .await?;
    }
    if let Some(t) = &new_tags {
        // access keys minted by a generator carry a copy
        c.execute(
            "UPDATE api_keys SET tags = ?1 WHERE id = ?2 OR parent_id = ?2",
            params![serde_json::to_string(t)?, id.as_str()],
        )
        .await?;
    }
    db::audit(
        &c,
        &p.actor,
        "key.update",
        Target::default(),
        None,
        Some(&json!({ "id": id, "expires_at": b.expires_at, "allowed_ips": b.allowed_ips, "tags": new_tags })),
    )
    .await?;
    changed(&s, &c, &p, name, "updated", owner).await;
    Ok(Json(json!({ "updated": id })))
}
async fn revoke_key(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let (name, owner, _) = managed(&c, &p, &id).await?;
    // access keys minted by a generator stop working through the parent check in authenticate
    c.execute(
        "UPDATE api_keys SET revoked = 1 WHERE id = ?1",
        params![id.as_str()],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "key.revoke",
        Target::default(),
        None,
        Some(&json!({ "id": id })),
    )
    .await?;
    changed(&s, &c, &p, name, "revoked", owner).await;
    Ok(Json(json!({ "revoked": id })))
}
/// Permanent: the row is gone (revoke keeps it for the history). Access keys minted by a generator go with it.
async fn delete_key(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let (name, owner, _) = managed(&c, &p, &id).await?;
    c.execute(
        "DELETE FROM api_keys WHERE id = ?1 OR parent_id = ?1",
        params![id.as_str()],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "key.delete",
        Target::default(),
        None,
        Some(&json!({ "id": id, "name": name })),
    )
    .await?;
    changed(&s, &c, &p, name, "deleted", owner).await;
    Ok(Json(json!({ "deleted": id })))
}
#[derive(Deserialize, Default)]
struct AccessQ {
    /// only keys minted by this generator
    generator: Option<String>,
    /// active (default) | expired | revoked | all. A revoked or expired generator takes its access keys with it.
    status: Option<String>,
    /// case-insensitive match on the generator's name and owner
    q: Option<String>,
    page: Option<i64>,
    per_page: Option<i64>,
}
/// Minted access keys, newest first. Admins see all, everyone else those of generators they created.
/// Expired rows stay until the access log is truncated (System page), which removes those that expired before its cutoff.
async fn list_access_keys(State(s): State<AppState>, h: HeaderMap, Query(f): Query<AccessQ>) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    let status = f.status.unwrap_or_else(|| "active".into());
    if !["active", "expired", "revoked", "all"].contains(&status.as_str()) {
        return Err(bad("status must be active, expired, revoked or all"));
    }
    let pat = crate::paging::like(&f.q.unwrap_or_default());
    let paging = crate::paging::Paging::new(f.page, f.per_page);
    let c = db::connect(&s.db).await?;
    let now = now_ms();
    let filter = "FROM api_keys k JOIN api_keys g ON g.id = k.parent_id LEFT JOIN users u ON u.id = k.created_by
             WHERE k.kind = 'access' AND (?1 OR k.created_by = ?2)
               AND (?3 = '' OR k.parent_id = ?3)
               AND (?4 = 'all'
                    OR (?4 = 'revoked' AND (k.revoked = 1 OR g.revoked = 1))
                    OR (?4 = 'expired' AND k.revoked = 0 AND g.revoked = 0 AND (k.expires_at <= ?5 OR g.expires_at <= ?5))
                    OR (?4 = 'active' AND k.revoked = 0 AND g.revoked = 0 AND k.expires_at > ?5 AND (g.expires_at IS NULL OR g.expires_at > ?5)))
               AND lower(k.name || ' ' || coalesce(u.username, '')) LIKE ?6 ESCAPE '\\'";
    let args = || {
        params![
            p.admin as i64,
            me.id.as_str(),
            f.generator.clone().unwrap_or_default(),
            status.as_str(),
            now.clone(),
            pat.as_str()
        ]
    };
    let mut total = 0;
    if paging.is_some() {
        let mut r = c
            .query(&format!("SELECT COUNT(*) {filter}"), args())
            .await?;
        total = r.next().await?.map_or(Ok(0), |r| r.get::<i64>(0))?;
    }
    let page_sql = paging.map_or(String::new(), |pg| {
        format!(" LIMIT {} OFFSET {}", pg.per_page, pg.offset())
    });
    let mut rows = c
        .query(
            &format!(
                "SELECT k.id, k.parent_id, k.name, k.role, k.namespaces, k.environments, k.revoked, g.revoked, k.created_at, k.expires_at, u.username, k.allowed_ips,
                        (SELECT COUNT(*) FROM access_log l WHERE l.key_id = k.id),
                        (SELECT MAX(l.ts) FROM access_log l WHERE l.key_id = k.id),
                        (SELECT substr(group_concat(DISTINCT l.ip), 1, 200) FROM access_log l WHERE l.key_id = k.id)
                 {filter} ORDER BY k.created_at DESC{page_sql}"
            ),
            args(),
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        let expires_at = db::s(&r, 9)?;
        out.push(json!({
            "id": db::s(&r, 0)?, "generator_id": db::s(&r, 1)?, "generator_name": db::s(&r, 2)?, "role": db::s(&r, 3)?,
            "namespaces": serde_json::from_str::<serde_json::Value>(&db::s(&r, 4)?)?,
            "environments": serde_json::from_str::<serde_json::Value>(&db::s(&r, 5)?)?,
            "revoked": r.get::<i64>(6)? != 0, "generator_revoked": r.get::<i64>(7)? != 0,
            "created_at": db::s(&r, 8)?, "expired": expires_at <= now, "expires_at": expires_at,
            "created_by": db::opt(&r, 10),
            "allowed_ips": serde_json::from_str::<serde_json::Value>(&db::s(&r, 11)?)?,
            "calls": r.get::<i64>(12)?, "last_used": db::opt(&r, 13), "ips": db::opt(&r, 14),
        }));
    }
    Ok(Json(match paging {
        Some(pg) => pg.envelope(out, total),
        None => json!(out),
    }))
}
/// Ends one minted access key at once; its generator and sibling keys keep working.
async fn revoke_access_key(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    let c = db::connect(&s.db).await?;
    let n = c
        .execute(
            "UPDATE api_keys SET revoked = 1 WHERE id = ?1 AND kind = 'access' AND (?2 OR created_by = ?3)",
            params![id.as_str(), p.admin as i64, me.id.as_str()],
        )
        .await?;
    if n == 0 {
        return Err(AppError::NotFound("key not found".into()));
    }
    db::audit(
        &c,
        &p.actor,
        "key.revoke",
        Target::default(),
        None,
        Some(&json!({ "id": id, "kind": "access" })),
    )
    .await?;
    Ok(Json(json!({ "revoked": id })))
}
#[derive(Deserialize)]
struct Mint {
    /// Seconds, 60 to 3600 (default 3600).
    ttl_seconds: Option<i64>,
}
/// Called with a generator key: issues an access key with the generator's scope that expires on its own.
async fn mint_access_key(State(s): State<AppState>, h: HeaderMap, body: Option<Json<Mint>>) -> R {
    let p = authenticate_mint(&s, &h).await?;
    let ttl = body.and_then(|b| b.0.ttl_seconds).unwrap_or(ACCESS_TTL_MAX);
    if !(60..=ACCESS_TTL_MAX).contains(&ttl) {
        return Err(bad("ttl_seconds must be between 60 and 3600"));
    }
    let gen_id = p.key_id.as_deref().ok_or(AppError::Unauthorized)?;
    let c = db::connect(&s.db).await?;
    let (id, token) = (uuid::Uuid::new_v4().to_string(), new_token("aba_"));
    let expires = ts(Utc::now() + Duration::seconds(ttl));
    // never outlives the generator
    c.execute(
        "INSERT INTO api_keys(id, name, key_hash, role, namespaces, environments, approval_envs, created_by, created_at, edit_namespaces, edit_environments, kind, expires_at, default_namespace, default_environment, tags, allowed_ips, parent_id)
         SELECT ?1, name, ?2, role, namespaces, environments, approval_envs, created_by, ?3, edit_namespaces, edit_environments, 'access', MIN(?4, COALESCE(expires_at, ?4)), default_namespace, default_environment, tags, allowed_ips, id
         FROM api_keys WHERE id = ?5",
        params![id.as_str(), sha_hex(&token), now_ms(), expires.as_str(), gen_id],
    )
    .await?;
    Ok(Json(
        json!({ "token": token, "expires_at": expires, "expires_in": ttl }),
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expiry_rules() {
        let at = |d: Duration| ts(Utc::now() + d);
        assert!(check_expiry("user", None).is_err(), "user keys must expire");
        assert!(check_expiry("service", None).unwrap().is_none());
        assert!(
            check_expiry("user", Some(&at(Duration::days(30))))
                .unwrap()
                .is_some()
        );
        assert!(check_expiry("user", Some(&at(Duration::days(95)))).is_err());
        assert!(check_expiry("service", Some(&at(Duration::days(400)))).is_ok());
        assert!(check_expiry("service", Some(&at(Duration::days(-1)))).is_err());
        assert!(check_expiry("service", Some("tomorrow")).is_err());
    }
    #[test]
    fn ip_list_validation() {
        assert!(check_ips(&["10.0.0.0/8".into(), "::1".into()]).is_ok());
        assert!(check_ips(&["10.0.0.0/40".into()]).is_err());
        assert!(check_ips(&["nope".into()]).is_err());
    }
}
