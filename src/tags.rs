//! Tags on flags. Anyone who can edit a flag's namespace may tag it; unknown tag names are created on the fly.
//! A tag's colour is global: only its creator and admins may change it.
use crate::{
    AppState,
    api::{R, bad, check_color},
    auth::authenticate,
    db::{self, Target},
    error::AppError,
    model::valid_name,
    notice::{self, Notice, Resource},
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
use std::collections::HashMap;

const MAX_PER_FLAG: usize = 10;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/tags", get(list))
        .route("/v1/tags/:name", put(upsert))
        .route("/v1/namespaces/:ns/flags/:key/tags", put(set_flag_tags))
        .route("/v1/namespaces/:ns/flags/:key/icon", put(set_flag_icon))
}

/// Sorted, deduplicated, validated tag names.
pub fn clean(tags: &[String]) -> Result<Vec<String>, AppError> {
    let mut t: Vec<String> = tags.to_vec();
    t.sort();
    t.dedup();
    if t.len() > MAX_PER_FLAG {
        return Err(bad(&format!("a flag takes at most {MAX_PER_FLAG} tags")));
    }
    if let Some(x) = t.iter().find(|x| !valid_name(x)) {
        return Err(bad(&format!("tag '{x}': use 1-64 chars of a-z 0-9 - _ .")));
    }
    Ok(t)
}

/// Stores the tag set of a flag (replacing the old one). Creates unknown tags.
pub async fn set(
    c: &Connection,
    ns: &str,
    key: &str,
    tags: &[String],
    creator: Option<&str>,
) -> Result<Vec<String>, AppError> {
    let t = clean(tags)?;
    c.execute(
        "DELETE FROM flag_tags WHERE namespace = ?1 AND flag_key = ?2",
        params![ns, key],
    )
    .await?;
    for x in &t {
        c.execute(
            "INSERT OR IGNORE INTO tags(name, created_by) VALUES (?1, ?2)",
            params![
                x.as_str(),
                creator.map_or(libsql::Value::Null, |u| libsql::Value::Text(u.into()))
            ],
        )
        .await?;
        c.execute(
            "INSERT INTO flag_tags(namespace, flag_key, tag) VALUES (?1,?2,?3)",
            params![ns, key, x.as_str()],
        )
        .await?;
    }
    Ok(t)
}

/// flag key -> tags, for one namespace.
pub async fn for_namespace(
    c: &Connection,
    ns: &str,
) -> Result<HashMap<String, Vec<String>>, AppError> {
    let mut rows = c
        .query(
            "SELECT flag_key, tag FROM flag_tags WHERE namespace = ?1 ORDER BY tag",
            params![ns],
        )
        .await?;
    let mut m: HashMap<String, Vec<String>> = HashMap::new();
    while let Some(r) = rows.next().await? {
        m.entry(db::s(&r, 0)?).or_default().push(db::s(&r, 1)?);
    }
    Ok(m)
}

/// Creator and admins may change a tag.
fn may_edit(p: &crate::auth::Principal, created_by: Option<&str>) -> bool {
    p.admin || (p.perms.write && created_by.is_some() && created_by == p.owner_id.as_deref())
}

async fn list(State(s): State<AppState>, h: HeaderMap) -> R {
    let p = authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let mut rows = c.query("SELECT t.name, t.color, COUNT(f.tag), t.created_by FROM tags t LEFT JOIN flag_tags f ON f.tag = t.name GROUP BY t.name ORDER BY t.name", ()).await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(json!({ "name": db::s(&r, 0)?, "color": db::opt(&r, 1), "uses": r.get::<i64>(2)?, "can_edit": may_edit(&p, db::opt(&r, 3).as_deref()) }));
    }
    Ok(Json(Value::Array(out)))
}

#[derive(Deserialize)]
struct Colour {
    /// `#rrggbb`; empty or null = automatic.
    color: Option<String>,
}

/// Creates the tag or changes its colour.
async fn upsert(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(name): Path<String>,
    Json(b): Json<Colour>,
) -> R {
    let p = authenticate(&s, &h).await?;
    if !valid_name(&name) {
        return Err(bad("tag must be 1-64 chars of a-z 0-9 - _ ."));
    }
    let color = b.color.filter(|c| !c.is_empty());
    check_color(&color)?;
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            "SELECT created_by FROM tags WHERE name = ?1",
            params![name.as_str()],
        )
        .await?;
    let color_v = color
        .clone()
        .map_or(libsql::Value::Null, libsql::Value::Text);
    let me = p
        .owner_id
        .clone()
        .map_or(libsql::Value::Null, libsql::Value::Text);
    let (created, created_by) = match rows.next().await? {
        Some(r) if !may_edit(&p, db::opt(&r, 0).as_deref()) => {
            return Err(AppError::Denied(
                "only the tag's creator or an admin can change it".into(),
            ));
        }
        Some(r) => {
            c.execute(
                "UPDATE tags SET color = ?1, updated_by = ?2 WHERE name = ?3",
                params![color_v, me, name.as_str()],
            )
            .await?;
            (false, db::opt(&r, 0))
        }
        None if p.perms.write => {
            c.execute(
                "INSERT INTO tags(name, color, created_by) VALUES (?1, ?2, ?3)",
                params![name.as_str(), color_v, me.clone()],
            )
            .await?;
            (true, p.owner_id.clone())
        }
        None => return Err(AppError::Forbidden),
    };
    drop(rows);
    db::audit(
        &c,
        &p.actor,
        "tag.update",
        Target::default(),
        None,
        Some(&json!({ "tag": name, "color": color })),
    )
    .await?;
    notice::send(
        &s,
        &c,
        Notice::ResourceSaved(Resource {
            kind: "tag",
            name: name.clone(),
            scope: None,
            created,
            by: p.actor.clone(),
            by_id: p.owner_id.clone(),
            created_by,
        }),
    )
    .await;
    Ok(Json(json!({ "name": name, "color": color })))
}

#[derive(Deserialize)]
struct SetTags {
    tags: Vec<String>,
}

async fn set_flag_tags(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key)): Path<(String, String)>,
    Json(b): Json<SetTags>,
) -> R {
    let p = authenticate(&s, &h).await?;
    if !p.can_write(&ns, None) {
        return Err(AppError::Forbidden);
    }
    let c = db::connect(&s.db).await?;
    if db::get_flag(&c, &ns, &key).await?.is_none() {
        return Err(AppError::NotFound("flag not found".into()));
    }
    let tx = c.transaction().await?;
    let before = for_namespace(&tx, &ns)
        .await?
        .remove(&key)
        .unwrap_or_default();
    let tags = set(&tx, &ns, &key, &b.tags, p.owner_id.as_deref()).await?;
    db::audit(
        &tx,
        &p.actor,
        "flag.tags",
        Target {
            ns: Some(&ns),
            flag: Some(&key),
            env: None,
        },
        Some(&json!(before)),
        Some(&json!(tags)),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "tags": tags })))
}

#[derive(Deserialize)]
struct SetIcon {
    /// null resets to the default for the flag's kind.
    icon: Option<String>,
}
async fn set_flag_icon(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key)): Path<(String, String)>,
    Json(b): Json<SetIcon>,
) -> R {
    let p = authenticate(&s, &h).await?;
    if !p.can_write(&ns, None) {
        return Err(AppError::Forbidden);
    }
    if b.icon
        .as_deref()
        .is_some_and(|i| !crate::model::valid_icon(i))
    {
        return Err(AppError::BadRequest(
            "icon must be 1-32 chars of a-z 0-9 -".into(),
        ));
    }
    let c = db::connect(&s.db).await?;
    let Some(mut flag) = db::get_flag(&c, &ns, &key).await? else {
        return Err(AppError::NotFound("flag not found".into()));
    };
    c.execute(
        "UPDATE flags SET icon = ?1 WHERE namespace = ?2 AND flag_key = ?3",
        params![
            b.icon
                .clone()
                .map_or(libsql::Value::Null, libsql::Value::Text),
            ns.as_str(),
            key.as_str()
        ],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "flag.icon",
        Target {
            ns: Some(&ns),
            flag: Some(&key),
            env: None,
        },
        Some(&json!(flag.icon)),
        Some(&json!(b.icon)),
    )
    .await?;
    flag.icon = b.icon.clone();
    s.cache.put_flag(&flag).await;
    Ok(Json(json!({ "icon": b.icon })))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_sorts_dedups_and_validates() {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            clean(&v(&["release", "backend", "release"])).unwrap(),
            v(&["backend", "release"])
        );
        assert!(clean(&v(&["Has Space"])).is_err());
        assert!(clean(&(0..11).map(|i| format!("t{i}")).collect::<Vec<_>>()).is_err());
    }
}
