//! Named JSON Schemas for A/B flag values. A flag bound to a schema (`flags.schema_id`) only accepts variant values
//! that validate against it, at creation and whenever the schema is edited. Schemas are compiled without remote
//! `$ref` resolution (the crate's http features are off), so a schema can never make the server fetch a URL.

use crate::{
    AppState,
    api::{R, bad},
    auth::{authenticate, now_ms},
    db::{self, Target},
    error::AppError,
    model::Variant,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{get, put},
};
use libsql::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/schemas", get(list).post(create))
        .route("/v1/schemas/:id", put(update).delete(remove))
}

/// Errors if `schema` is not a valid JSON Schema.
fn compile(schema: &Value) -> Result<jsonschema::Validator, AppError> {
    jsonschema::validator_for(schema).map_err(|e| bad(&format!("not a valid JSON Schema: {e}")))
}

/// Every variant value must validate. The message names the variant and the first problem.
pub fn check_values(schema: &Value, variants: &[Variant]) -> Result<(), AppError> {
    let v = compile(schema)?;
    for var in variants {
        if let Some(e) = v.iter_errors(&var.value).next() {
            return Err(bad(&format!(
                "variant '{}' does not match the schema: {e}",
                var.key
            )));
        }
    }
    Ok(())
}

/// The schema a flag is bound to, if any.
pub async fn for_flag(c: &Connection, ns: &str, key: &str) -> Result<Option<String>, AppError> {
    let mut r = c
        .query(
            "SELECT schema_id FROM flags WHERE namespace = ?1 AND flag_key = ?2",
            params![ns, key],
        )
        .await?;
    Ok(r.next().await?.and_then(|r| db::opt(&r, 0)))
}

pub async fn load(c: &Connection, id: &str) -> Result<Value, AppError> {
    let mut r = c
        .query("SELECT schema FROM json_schemas WHERE id = ?1", params![id])
        .await?;
    match r.next().await? {
        Some(r) => Ok(serde_json::from_str(&db::s(&r, 0)?)?),
        None => Err(bad("unknown schema_id")),
    }
}

/// Most used first, then by name.
async fn list(State(s): State<AppState>, h: HeaderMap) -> R {
    authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            "SELECT j.id, j.name, j.description, j.schema, j.updated_at, COUNT(f.flag_key) AS uses
             FROM json_schemas j LEFT JOIN flags f ON f.schema_id = j.id
             GROUP BY j.id ORDER BY uses DESC, j.name",
            (),
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(json!({
            "id": db::s(&r, 0)?, "name": db::s(&r, 1)?, "description": db::s(&r, 2)?,
            "schema": serde_json::from_str::<Value>(&db::s(&r, 3)?)?, "updated_at": db::s(&r, 4)?, "uses": r.get::<i64>(5)?,
        }));
    }
    Ok(Json(json!(out)))
}

#[derive(Deserialize)]
struct Body {
    name: String,
    #[serde(default)]
    description: String,
    schema: Value,
}

fn check_body(b: &Body) -> Result<(), AppError> {
    let n = b.name.trim();
    if n.is_empty() || n.len() > 100 {
        return Err(bad("name must be 1-100 characters"));
    }
    if b.description.len() > 1000 {
        return Err(bad("description must be at most 1000 characters"));
    }
    compile(&b.schema).map(|_| ())
}

fn unique(e: libsql::Error) -> AppError {
    if e.to_string().contains("UNIQUE") {
        AppError::Conflict("a schema with that name already exists".into())
    } else {
        e.into()
    }
}

async fn create(State(s): State<AppState>, h: HeaderMap, Json(b): Json<Body>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    check_body(&b)?;
    let c = db::connect(&s.db).await?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = now_ms();
    c.execute(
        "INSERT INTO json_schemas(id, name, description, schema, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
        params![id.as_str(), b.name.trim(), b.description.as_str(), b.schema.to_string(), now.as_str()],
    )
    .await
    .map_err(unique)?;
    db::audit(
        &c,
        &p.actor,
        "schema.create",
        Target::default(),
        None,
        Some(&json!({ "id": id, "name": b.name.trim() })),
    )
    .await?;
    Ok(Json(json!({ "id": id })))
}

/// Editing a schema must not strand flags: every bound flag's variants are re-checked first.
async fn update(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(b): Json<Body>,
) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    check_body(&b)?;
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            "SELECT namespace, flag_key, variants FROM flags WHERE schema_id = ?1",
            params![id.as_str()],
        )
        .await?;
    while let Some(r) = rows.next().await? {
        let variants: Vec<Variant> = serde_json::from_str(&db::s(&r, 2)?)?;
        check_values(&b.schema, &variants).map_err(|e| match e {
            AppError::BadRequest(m) => AppError::Conflict(format!(
                "flag {}/{}: {m}",
                db::s(&r, 0).unwrap_or_default(),
                db::s(&r, 1).unwrap_or_default()
            )),
            other => other,
        })?;
    }
    drop(rows);
    let n = c
        .execute(
            "UPDATE json_schemas SET name = ?1, description = ?2, schema = ?3, updated_at = ?4 WHERE id = ?5",
            params![b.name.trim(), b.description.as_str(), b.schema.to_string(), now_ms(), id.as_str()],
        )
        .await
        .map_err(unique)?;
    if n == 0 {
        return Err(AppError::NotFound("schema not found".into()));
    }
    db::audit(
        &c,
        &p.actor,
        "schema.update",
        Target::default(),
        None,
        Some(&json!({ "id": id, "name": b.name.trim() })),
    )
    .await?;
    Ok(Json(json!({ "id": id })))
}

async fn remove(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    let c = db::connect(&s.db).await?;
    let mut used = c
        .query(
            "SELECT COUNT(*) FROM flags WHERE schema_id = ?1",
            params![id.as_str()],
        )
        .await?;
    if used
        .next()
        .await?
        .map_or(0, |r| r.get::<i64>(0).unwrap_or(0))
        > 0
    {
        return Err(AppError::Conflict("flags still use this schema".into()));
    }
    drop(used);
    if c.execute(
        "DELETE FROM json_schemas WHERE id = ?1",
        params![id.as_str()],
    )
    .await?
        == 0
    {
        return Err(AppError::NotFound("schema not found".into()));
    }
    db::audit(
        &c,
        &p.actor,
        "schema.delete",
        Target::default(),
        None,
        Some(&json!({ "id": id })),
    )
    .await?;
    Ok(Json(json!({ "deleted": id })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(k: &str, v: Value) -> Variant {
        Variant {
            key: k.into(),
            value: v,
        }
    }

    #[test]
    fn values_must_match_and_bad_schemas_are_refused() {
        let schema = json!({ "type": "object", "required": ["color"], "properties": { "color": { "type": "string" } } });
        assert!(check_values(&schema, &[var("a", json!({ "color": "red" }))]).is_ok());
        assert!(check_values(&schema, &[var("a", json!({ "color": 1 }))]).is_err());
        assert!(check_values(&schema, &[var("a", json!("plain text"))]).is_err());
        assert!(compile(&json!({ "type": "nonsense" })).is_err());
        assert!(
            compile(&json!({ "$ref": "https://example.com/x.json" })).is_err(),
            "remote refs are never fetched"
        );
    }
}
