//! API keys minted by logged-in users. A key can never exceed its creator's permissions and inherits
//! their approval requirements. Keys cannot mint keys, manage users or decide approvals.

use crate::{
    AppState,
    api::{R, bad},
    auth::*,
    db::{self, Target},
    error::AppError,
    notice::{self, ApiKey, Notice},
    users::check_list,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{delete, post},
};
use libsql::params;
use serde::Deserialize;
use serde_json::json;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/keys", post(create_key).get(list_keys))
        .route("/v1/keys/:id", delete(revoke_key))
}

#[derive(Deserialize)]
struct NewKey {
    name: String,
    /// false (default) = read-only: evaluate and view.
    #[serde(default)]
    write: bool,
    namespaces: Vec<String>,
    /// Defaults to the creator's own environments.
    environments: Option<Vec<String>>,
    /// Where `write` applies; omitted = same as `namespaces` / `environments`.
    edit_namespaces: Option<Vec<String>>,
    edit_environments: Option<Vec<String>>,
}

async fn create_key(State(s): State<AppState>, h: HeaderMap, Json(b): Json<NewKey>) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    if b.name.trim().is_empty() || b.name.len() > 64 {
        return Err(bad("name must be 1-64 characters"));
    }
    let environments = b
        .environments
        .unwrap_or_else(|| p.perms.environments.clone());
    if b.namespaces.is_empty() || environments.is_empty() {
        return Err(bad("namespaces and environments must not be empty"));
    }
    check_list("namespaces", &b.namespaces)?;
    check_list("environments", &environments)?;
    let edit_namespaces = b.edit_namespaces.unwrap_or_else(|| b.namespaces.clone());
    let edit_environments = b.edit_environments.unwrap_or_else(|| environments.clone());
    check_list("edit_namespaces", &edit_namespaces)?;
    check_list("edit_environments", &edit_environments)?;
    let perms = Perms {
        namespaces: b.namespaces,
        environments,
        edit_namespaces,
        edit_environments,
        write: b.write,
        approval_envs: p.perms.approval_envs.clone(),
        add_users: false,
        delete_users: false,
        approve: false,
    };
    if !perms.is_subset_of(&p.perms) {
        return Err(AppError::Denied(
            "an API key cannot have more access than you do".into(),
        ));
    }
    let (id, token) = (uuid::Uuid::new_v4().to_string(), new_token("abk_"));
    let c = db::connect(&s.db).await?;
    c.execute(
        "INSERT INTO api_keys(id, name, key_hash, role, namespaces, environments, approval_envs, created_by, created_at, edit_namespaces, edit_environments)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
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
            serde_json::to_string(&perms.edit_environments)?
        ],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "key.create",
        Target::default(),
        None,
        Some(&json!({ "id": id, "name": b.name, "permissions": perms })),
    )
    .await?;
    notice::send(
        &s,
        &c,
        Notice::ApiKeyChanged(ApiKey {
            name: b.name.clone(),
            action: "created",
            by: p.actor.clone(),
            owner_id: Some(me.id.clone()),
        }),
    )
    .await;
    // the token is shown exactly once; only its hash is stored
    Ok(Json(
        json!({ "id": id, "name": b.name, "token": token, "permissions": perms }),
    ))
}

async fn list_keys(State(s): State<AppState>, h: HeaderMap) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    let c = db::connect(&s.db).await?;
    // admins see every key, everyone else the keys they created
    let mut rows = c
        .query(
            "SELECT k.id, k.name, k.role, k.namespaces, k.environments, k.approval_envs, k.revoked, k.created_at, u.username, k.edit_namespaces, k.edit_environments
             FROM api_keys k LEFT JOIN users u ON u.id = k.created_by
             WHERE ?1 OR k.created_by = ?2 ORDER BY k.created_at DESC",
            params![p.admin as i64, me.id.as_str()],
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(json!({
            "id": db::s(&r, 0)?, "name": db::s(&r, 1)?, "role": db::s(&r, 2)?,
            "namespaces": serde_json::from_str::<serde_json::Value>(&db::s(&r, 3)?)?,
            "environments": serde_json::from_str::<serde_json::Value>(&db::s(&r, 4)?)?,
            "approval_envs": serde_json::from_str::<serde_json::Value>(&db::s(&r, 5)?)?,
            "edit_namespaces": serde_json::from_str::<serde_json::Value>(&db::s(&r, 9)?)?,
            "edit_environments": serde_json::from_str::<serde_json::Value>(&db::s(&r, 10)?)?,
            "revoked": r.get::<i64>(6)? != 0, "created_at": db::s(&r, 7)?, "created_by": db::opt(&r, 8),
        }));
    }
    Ok(Json(json!(out)))
}

async fn revoke_key(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            "SELECT name, created_by FROM api_keys WHERE id = ?1 AND (?2 OR created_by = ?3)",
            params![id.as_str(), p.admin as i64, me.id.as_str()],
        )
        .await?;
    let Some(r) = rows.next().await? else {
        return Err(AppError::NotFound("key not found".into()));
    };
    let (name, owner) = (db::s(&r, 0)?, db::opt(&r, 1));
    drop(rows);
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
    notice::send(
        &s,
        &c,
        Notice::ApiKeyChanged(ApiKey {
            name,
            action: "revoked",
            by: p.actor.clone(),
            owner_id: owner,
        }),
    )
    .await;
    Ok(Json(json!({ "revoked": id })))
}
