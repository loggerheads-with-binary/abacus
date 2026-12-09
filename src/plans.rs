//! The registry of plan names offered to targeting rules and segments. Global; only admins change it.
//! Evaluation does not read it (rules match the plan string the caller sends); it feeds the UI's suggestions and
//! guards deletes: a plan that any flag config or segment names cannot be removed.
use crate::{
    AppState,
    api::{R, bad},
    auth::authenticate,
    db::{self, Target},
    error::AppError,
    model::valid_plan,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::get,
};
use chrono::Utc;
use libsql::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/plans", get(list).post(create))
        .route("/v1/plans/:name", axum::routing::delete(remove))
}

#[derive(Deserialize)]
struct Body {
    name: String,
    #[serde(default)]
    description: String,
}

/// "ns/flag (env)" for every config, and "ns/segment (segment)" for every segment, that names the plan.
async fn usage(c: &Connection, name: &str) -> Result<Vec<String>, AppError> {
    let mut out = vec![];
    for sql in [
        "SELECT DISTINCT fc.namespace || '/' || fc.flag_key || ' (' || fc.env || ')'
         FROM flag_configs fc, json_each(fc.config, '$.rules') r, json_each(r.value, '$.plans') p
         WHERE p.value = ?1 ORDER BY 1",
        "SELECT DISTINCT s.namespace || '/' || s.name || ' (segment)'
         FROM segments s, json_each(s.definition, '$.plans') p WHERE p.value = ?1 ORDER BY 1",
    ] {
        let mut rows = c.query(sql, params![name]).await?;
        while let Some(r) = rows.next().await? {
            out.push(db::s(&r, 0)?);
        }
    }
    Ok(out)
}

async fn list(State(s): State<AppState>, h: HeaderMap) -> R {
    authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let mut out = vec![];
    let mut rows = c
        .query(
            "SELECT name, description, created_by, created_at FROM plans ORDER BY created_at, name",
            (),
        )
        .await?;
    while let Some(r) = rows.next().await? {
        out.push(json!({
            "name": db::s(&r, 0)?, "description": db::s(&r, 1)?,
            "created_by": db::opt(&r, 2), "created_at": db::s(&r, 3)?,
        }));
    }
    drop(rows);
    for p in out.iter_mut() {
        p["used_by"] = json!(usage(&c, p["name"].as_str().unwrap_or_default()).await?);
    }
    Ok(Json(Value::Array(out)))
}

async fn create(State(s): State<AppState>, h: HeaderMap, Json(b): Json<Body>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    if !valid_plan(&b.name) {
        return Err(bad(
            "plan name must be 1-64 letters, digits, '-', '_' or '.'",
        ));
    }
    if b.description.len() > 200 {
        return Err(bad("description is at most 200 characters"));
    }
    let c = db::connect(&s.db).await?;
    if db::exists(&c, "plans", &b.name).await? {
        return Err(AppError::Conflict(
            "a plan with that name already exists".into(),
        ));
    }
    c.execute(
        "INSERT INTO plans(name, description, created_by, created_at) VALUES (?1,?2,?3,?4)",
        params![
            b.name.as_str(),
            b.description.as_str(),
            p.actor.as_str(),
            Utc::now().to_rfc3339()
        ],
    )
    .await?;
    let after = json!({ "name": b.name, "description": b.description });
    db::audit(
        &c,
        &p.actor,
        "plan.create",
        Target::default(),
        None,
        Some(&after),
    )
    .await?;
    Ok(Json(after))
}

async fn remove(State(s): State<AppState>, h: HeaderMap, Path(name): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    let c = db::connect(&s.db).await?;
    if !db::exists(&c, "plans", &name).await? {
        return Err(AppError::NotFound("plan not found".into()));
    }
    let used = usage(&c, &name).await?;
    if !used.is_empty() {
        return Err(AppError::Conflict(format!(
            "the plan is targeted by {}; remove it there first",
            used.join(", ")
        )));
    }
    c.execute("DELETE FROM plans WHERE name = ?1", params![name.as_str()])
        .await?;
    db::audit(
        &c,
        &p.actor,
        "plan.delete",
        Target::default(),
        Some(&json!({ "name": name })),
        None,
    )
    .await?;
    Ok(Json(json!({ "deleted": name })))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn a_plan_named_by_a_segment_is_in_use() {
        let db = libsql::Builder::new_local(":memory:")
            .build()
            .await
            .unwrap();
        let c = db.connect().unwrap();
        c.execute_batch(include_str!("../init.sql")).await.unwrap();
        c.execute_batch(include_str!("../migrations/0016_segments.sql"))
            .await
            .unwrap();
        c.execute_batch(include_str!("../migrations/0020_plans.sql"))
            .await
            .unwrap();
        c.execute(
            "INSERT INTO segments(namespace, name, definition, version, created_at, updated_at) VALUES ('default','paid','{\"plans\":[\"pro\"]}',1,'t','t')",
            (),
        )
        .await
        .unwrap();
        assert!(usage(&c, "free").await.unwrap().is_empty());
        assert_eq!(
            usage(&c, "pro").await.unwrap(),
            vec!["default/paid (segment)"]
        );
    }
}
