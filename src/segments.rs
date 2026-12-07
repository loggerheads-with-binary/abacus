//! Named targeting segments: a reusable set of countries, regions and plans, stored per namespace, optionally
//! negated and nesting other segments. A rule in a flag config refers to one by name (`rules[].segments`).
//! A segment applies to every environment of its namespace at once, so only principals that may edit all
//! environments, and need no approval anywhere, change them.
use crate::{
    AppState,
    api::{R, bad},
    auth::{Principal, authenticate},
    cache::Cache,
    db::{self, Target},
    error::AppError,
    eval,
    model::{EnvConfig, Segment, Segments, check_segment_graph, valid_name},
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{get, post, put},
};
use chrono::Utc;
use libsql::{Connection, Database, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

/// Names the import/export routes use; a segment could not be edited by name if it took one of them.
const RESERVED: [&str; 2] = ["import", "export"];
const MAX_IMPORT: usize = 500;
/// Segments read for one evaluation; beyond it the rest count as missing (the rule does not match).
const MAX_LOADED: usize = 100;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/namespaces/:ns/segments", get(list).post(create))
        .route("/v1/namespaces/:ns/segments/export", get(export))
        .route("/v1/namespaces/:ns/segments/import", post(import))
        .route(
            "/v1/namespaces/:ns/segments/:name",
            put(update).delete(remove),
        )
}

fn can_edit(p: &Principal, ns: &str) -> bool {
    p.can_write(ns, None)
        && p.perms.edit_environments.iter().any(|e| e == "*")
        && p.perms.approval_envs.is_empty()
}

fn require_edit(p: &Principal, ns: &str) -> Result<(), AppError> {
    if can_edit(p, ns) {
        Ok(())
    } else {
        Err(AppError::Denied(
            "editing segments needs write access to every environment of the namespace, and no approval requirement".into(),
        ))
    }
}

fn require_read(p: &Principal, ns: &str) -> Result<(), AppError> {
    if p.can_read(ns, None) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

/// (segment, flag, env) for every config that names a segment; `name` "" = all segments.
async fn usage(
    c: &Connection,
    ns: &str,
    name: &str,
) -> Result<Vec<(String, String, String)>, AppError> {
    let mut rows = c
        .query(
            "SELECT DISTINCT s.value, fc.flag_key, fc.env
             FROM flag_configs fc, json_each(fc.config, '$.rules') r, json_each(r.value, '$.segments') s
             WHERE fc.namespace = ?1 AND (?2 = '' OR s.value = ?2)
             ORDER BY 1, 2, 3",
            params![ns, name],
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push((db::s(&r, 0)?, db::s(&r, 1)?, db::s(&r, 2)?));
    }
    Ok(out)
}

/// (nested, parent) for every segment that nests another; `name` "" = all.
async fn nested_usage(
    c: &Connection,
    ns: &str,
    name: &str,
) -> Result<Vec<(String, String)>, AppError> {
    let mut rows = c
        .query(
            "SELECT j.value, s.name FROM segments s, json_each(s.definition, '$.segments') j
             WHERE s.namespace = ?1 AND (?2 = '' OR j.value = ?2) ORDER BY 1, 2",
            params![ns, name],
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push((db::s(&r, 0)?, db::s(&r, 1)?));
    }
    Ok(out)
}

struct Stored {
    version: i64,
    description: String,
    def: Segment,
}

async fn load_all(c: &Connection, ns: &str) -> Result<BTreeMap<String, Stored>, AppError> {
    let mut rows = c
        .query(
            "SELECT name, description, definition, version FROM segments WHERE namespace = ?1 ORDER BY name",
            params![ns],
        )
        .await?;
    let mut out = BTreeMap::new();
    while let Some(r) = rows.next().await? {
        out.insert(
            db::s(&r, 0)?,
            Stored {
                description: db::s(&r, 1)?,
                def: serde_json::from_str(&db::s(&r, 2)?)?,
                version: r.get::<i64>(3)?,
            },
        );
    }
    Ok(out)
}

/// Rejects a config whose rules name a segment that does not exist in `ns`.
pub async fn check_refs(c: &Connection, ns: &str, cfg: &EnvConfig) -> Result<(), AppError> {
    for n in eval::referenced(cfg) {
        if db::get_segment(c, ns, n).await?.is_none() {
            return Err(bad(&format!("a rule uses the unknown segment '{n}'")));
        }
    }
    Ok(())
}

/// The segments a config's rules use, plus every segment those nest, for `eval::evaluate`.
pub async fn load_for(
    cache: &Cache,
    db: &Database,
    ns: &str,
    cfg: &EnvConfig,
) -> Result<Segments, AppError> {
    let mut out = Segments::new();
    let mut seen = HashSet::new();
    let mut todo: Vec<String> = eval::referenced(cfg)
        .into_iter()
        .map(String::from)
        .collect();
    while let Some(n) = todo.pop() {
        if out.len() >= MAX_LOADED || !seen.insert(n.clone()) {
            continue;
        }
        if let Some(seg) = cache.segment(db, ns, &n).await? {
            todo.extend(seg.segments.iter().cloned());
            out.insert(n, seg);
        }
    }
    Ok(out)
}

fn view(name: &str, st: &Stored) -> Value {
    json!({
        "name": name, "description": st.description,
        "countries": st.def.countries, "country_groups": st.def.country_groups, "regions": st.def.regions, "plans": st.def.plans,
        "segments": st.def.segments, "negate": st.def.negate,
    })
}

async fn list(State(s): State<AppState>, h: HeaderMap, Path(ns): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    require_read(&p, &ns)?;
    let c = db::connect(&s.db).await?;
    let mut used: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (seg, flag, env) in usage(&c, &ns, "").await? {
        used.entry(seg)
            .or_default()
            .push(json!({ "flag": flag, "env": env }));
    }
    let mut parents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (child, parent) in nested_usage(&c, &ns, "").await? {
        parents.entry(child).or_default().push(parent);
    }
    let out: Vec<_> = load_all(&c, &ns)
        .await?
        .iter()
        .map(|(name, st)| {
            let mut v = view(name, st);
            v["version"] = json!(st.version);
            v["used_by"] = json!(used.remove(name).unwrap_or_default());
            v["used_by_segments"] = json!(parents.remove(name).unwrap_or_default());
            v
        })
        .collect();
    Ok(Json(json!(out)))
}

/// A document `import` accepts as it is, in this or another namespace.
async fn export(State(s): State<AppState>, h: HeaderMap, Path(ns): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    require_read(&p, &ns)?;
    let c = db::connect(&s.db).await?;
    let segments: Vec<_> = load_all(&c, &ns)
        .await?
        .iter()
        .map(|(n, st)| view(n, st))
        .collect();
    Ok(Json(json!({
        "format": "abacus-segments", "version": 1, "namespace": ns,
        "exported_at": Utc::now().to_rfc3339(), "segments": segments,
    })))
}

#[derive(Deserialize, Clone)]
struct Body {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(flatten)]
    def: Segment,
}

fn dedupe(v: &mut Vec<String>) {
    let mut seen = HashSet::new();
    v.retain(|x| seen.insert(x.clone()));
}

fn check_body(b: &mut Body) -> Result<(), AppError> {
    if b.description.len() > 1000 {
        return Err(bad("description must be at most 1000 characters"));
    }
    for l in [
        &mut b.def.countries,
        &mut b.def.country_groups,
        &mut b.def.regions,
        &mut b.def.plans,
        &mut b.def.segments,
    ] {
        dedupe(l);
    }
    b.def.validate().map_err(AppError::BadRequest)
}

fn check_name(n: &str) -> Result<(), AppError> {
    if !valid_name(n) {
        return Err(bad("name must be 1-64 chars of a-z 0-9 - _ ."));
    }
    if RESERVED.contains(&n) {
        return Err(bad(&format!("'{n}' is a reserved name")));
    }
    Ok(())
}

const DUPLICATE: &str = "a segment with that name already exists in this namespace";

fn unique(e: libsql::Error) -> AppError {
    if e.to_string().contains("UNIQUE") {
        AppError::Conflict(DUPLICATE.into())
    } else {
        e.into()
    }
}

#[derive(Default)]
struct Summary {
    created: Vec<String>,
    updated: Vec<String>,
    skipped: Vec<String>,
    /// What to put in the cache once the transaction has committed.
    written: Vec<(String, i64, Segment)>,
}

/// The one write path for create, update and import: all-or-nothing, and the namespace's whole graph of segments
/// (nesting included) must still be loop-free and shallow enough afterwards. An existing name is updated when
/// `overwrite`, otherwise left alone and reported as skipped. `dry_run` validates and reports without writing.
async fn apply(
    c: &Connection,
    p: &Principal,
    ns: &str,
    mut items: Vec<Body>,
    overwrite: bool,
    dry_run: bool,
) -> Result<Summary, AppError> {
    let mut names = HashSet::new();
    for b in &mut items {
        check_name(&b.name)?;
        check_body(b)?;
        if !names.insert(b.name.clone()) {
            return Err(bad(&format!("'{}' appears more than once", b.name)));
        }
    }
    crate::geo::check_groups(c, items.iter().flat_map(|b| &b.def.country_groups)).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    if !db::exists(&tx, "namespaces", ns).await? {
        return Err(AppError::NotFound("namespace not found".into()));
    }
    let old = load_all(&tx, ns).await?;
    let mut sum = Summary::default();
    let mut graph: Segments = old
        .iter()
        .map(|(n, s)| (n.clone(), s.def.clone()))
        .collect();
    let mut todo = vec![];
    for b in items {
        match (old.contains_key(&b.name), overwrite) {
            (true, false) => sum.skipped.push(b.name),
            (exists, _) => {
                graph.insert(b.name.clone(), b.def.clone());
                let list = if exists {
                    &mut sum.updated
                } else {
                    &mut sum.created
                };
                list.push(b.name.clone());
                todo.push((exists, b));
            }
        }
    }
    check_segment_graph(&graph).map_err(AppError::BadRequest)?;
    if dry_run {
        return Ok(sum);
    }
    for (exists, b) in todo {
        let now = Utc::now();
        let def = serde_json::to_string(&b.def)?;
        let target = Target {
            ns: Some(ns),
            ..Default::default()
        };
        let version = if exists {
            let before = &old[&b.name];
            let v = now.timestamp_millis().max(before.version + 1);
            tx.execute(
                "UPDATE segments SET description = ?1, definition = ?2, version = ?3, updated_at = ?4 WHERE namespace = ?5 AND name = ?6",
                params![b.description.as_str(), def.as_str(), v, now.to_rfc3339(), ns, b.name.as_str()],
            )
            .await?;
            db::audit(
                &tx,
                &p.actor,
                "segment.update",
                target,
                Some(&json!({ "name": b.name, "segment": before.def })),
                Some(&json!({ "name": b.name, "segment": b.def })),
            )
            .await?;
            v
        } else {
            let v = now.timestamp_millis();
            tx.execute(
                "INSERT INTO segments(namespace, name, description, definition, version, created_by, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
                params![ns, b.name.as_str(), b.description.as_str(), def.as_str(), v, p.actor.as_str(), now.to_rfc3339()],
            )
            .await
            .map_err(unique)?;
            db::audit(
                &tx,
                &p.actor,
                "segment.create",
                target,
                None,
                Some(&json!({ "name": b.name, "segment": b.def })),
            )
            .await?;
            v
        };
        sum.written.push((b.name, version, b.def));
    }
    tx.commit().await?;
    Ok(sum)
}

async fn cache_written(s: &AppState, ns: &str, sum: &Summary) {
    for (name, version, def) in &sum.written {
        s.cache.put_segment(ns, name, *version, def).await;
    }
}

async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(ns): Path<String>,
    Json(b): Json<Body>,
) -> R {
    let p = authenticate(&s, &h).await?;
    require_edit(&p, &ns)?;
    let c = db::connect(&s.db).await?;
    if db::get_segment(&c, &ns, &b.name).await?.is_some() {
        return Err(AppError::Conflict(DUPLICATE.into()));
    }
    let sum = apply(&c, &p, &ns, vec![b], false, false).await?;
    cache_written(&s, &ns, &sum).await;
    let (name, version, _) = &sum.written[0];
    Ok(Json(json!({ "name": name, "version": version })))
}

/// The name cannot change (rules refer to it); everything else can.
async fn update(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, name)): Path<(String, String)>,
    Json(mut b): Json<Body>,
) -> R {
    let p = authenticate(&s, &h).await?;
    require_edit(&p, &ns)?;
    let c = db::connect(&s.db).await?;
    if db::get_segment(&c, &ns, &name).await?.is_none() {
        return Err(AppError::NotFound("segment not found".into()));
    }
    b.name = name;
    let sum = apply(&c, &p, &ns, vec![b], true, false).await?;
    cache_written(&s, &ns, &sum).await;
    let (name, version, _) = &sum.written[0];
    Ok(Json(json!({ "name": name, "version": version })))
}

#[derive(Deserialize)]
struct ImportBody {
    segments: Vec<Body>,
    /// Replace segments that already exist. Default: leave them alone and list them as skipped.
    #[serde(default)]
    overwrite: bool,
    /// Check everything and report what would happen, without writing.
    #[serde(default)]
    dry_run: bool,
}

async fn import(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(ns): Path<String>,
    Json(b): Json<ImportBody>,
) -> R {
    let p = authenticate(&s, &h).await?;
    require_edit(&p, &ns)?;
    if b.segments.len() > MAX_IMPORT {
        return Err(bad(&format!("at most {MAX_IMPORT} segments per import")));
    }
    let c = db::connect(&s.db).await?;
    let sum = apply(&c, &p, &ns, b.segments, b.overwrite, b.dry_run).await?;
    cache_written(&s, &ns, &sum).await;
    Ok(Json(json!({
        "dry_run": b.dry_run, "created": sum.created, "updated": sum.updated, "skipped": sum.skipped,
    })))
}

/// Refused while a flag config or another segment still uses it, so nothing is left pointing at nothing.
async fn remove(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, name)): Path<(String, String)>,
) -> R {
    let p = authenticate(&s, &h).await?;
    require_edit(&p, &ns)?;
    let c = db::connect(&s.db).await?;
    let flags = usage(&c, &ns, &name).await?;
    let parents = nested_usage(&c, &ns, &name).await?;
    if !flags.is_empty() || !parents.is_empty() {
        let mut who: Vec<String> = parents
            .iter()
            .map(|(_, p)| format!("segment {p}"))
            .collect();
        who.extend(flags.iter().map(|(_, f, e)| format!("{f} ({e})")));
        let more = who.len().saturating_sub(5);
        who.truncate(5);
        return Err(AppError::Conflict(format!(
            "still used by {}{}",
            who.join(", "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        )));
    }
    let Some((_, old)) = db::get_segment(&c, &ns, &name).await? else {
        return Err(AppError::NotFound("segment not found".into()));
    };
    c.execute(
        "DELETE FROM segments WHERE namespace = ?1 AND name = ?2",
        params![ns.as_str(), name.as_str()],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "segment.delete",
        Target {
            ns: Some(&ns),
            ..Default::default()
        },
        Some(&json!({ "name": name, "segment": old })),
        None,
    )
    .await?;
    s.cache.drop_segment(&ns, &name).await;
    Ok(Json(json!({ "deleted": name })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Rule, Strategy};

    async fn setup() -> Connection {
        let d = libsql::Builder::new_local(":memory:")
            .build()
            .await
            .unwrap();
        let c = d.connect().unwrap();
        c.execute_batch(include_str!("../init.sql")).await.unwrap();
        c.execute_batch(include_str!("../migrations/0016_segments.sql"))
            .await
            .unwrap();
        c.execute_batch("INSERT INTO environments(name, created_at) VALUES ('prod', 'x')")
            .await
            .unwrap();
        c
    }

    fn cfg(segments: &[&str]) -> EnvConfig {
        EnvConfig {
            enabled: true,
            off_variant: None,
            salt: None,
            strategy: Strategy::Static {
                variant: "false".into(),
            },
            overrides: Default::default(),
            rules: vec![Rule {
                description: String::new(),
                countries: vec![],
                country_groups: vec![],
                regions: vec![],
                plans: vec![],
                segments: segments.iter().map(|s| s.to_string()).collect(),
                negate: false,
                variant: Some("true".into()),
                buckets: None,
                strategy: None,
            }],
        }
    }

    #[tokio::test]
    async fn usage_and_references_are_found() {
        let c = setup().await;
        c.execute(
            "INSERT INTO segments VALUES ('default', 'eu', '', '{\"countries\":[\"DE\"]}', 1, 'u', 'x', 'x')",
            (),
        )
        .await
        .unwrap();
        c.execute(
            "INSERT INTO flags VALUES ('default', 'f', 'boolean', '', '[]', 'x')",
            (),
        )
        .await
        .unwrap();
        c.execute(
            "INSERT INTO flags VALUES ('default', 'g', 'boolean', '', '[]', 'x')",
            (),
        )
        .await
        .unwrap();
        for (flag, cfg) in [("f", cfg(&["eu", "other"])), ("g", cfg(&[]))] {
            c.execute(
                "INSERT INTO flag_configs VALUES ('default', ?1, 'prod', 1, ?2, 'x')",
                params![flag, serde_json::to_string(&cfg).unwrap()],
            )
            .await
            .unwrap();
        }
        // only flag f names segments, and a segment name filters the result
        let all = usage(&c, "default", "").await.unwrap();
        assert_eq!(all.len(), 2);
        let eu = usage(&c, "default", "eu").await.unwrap();
        assert_eq!(eu, [("eu".into(), "f".into(), "prod".into())]);
        assert!(usage(&c, "other-ns", "eu").await.unwrap().is_empty());
        // existing segment passes, unknown one is refused, a config without rules passes
        assert!(check_refs(&c, "default", &cfg(&["eu"])).await.is_ok());
        assert!(
            check_refs(&c, "default", &cfg(&["eu", "nope"]))
                .await
                .is_err()
        );
        assert!(check_refs(&c, "other-ns", &cfg(&["eu"])).await.is_err());
        assert!(check_refs(&c, "default", &cfg(&[])).await.is_ok());
    }

    #[test]
    fn bodies_are_checked_and_deduplicated() {
        let body = |v: serde_json::Value| serde_json::from_value::<Body>(v).unwrap();
        let mut b = body(json!({ "name": "x", "countries": ["DE", "DE", "FR"], "plans": ["pro"] }));
        check_body(&mut b).unwrap();
        assert_eq!(b.def.countries, ["DE", "FR"]);
        for bad in [
            json!({ "name": "x" }),
            json!({ "name": "x", "countries": ["de"] }),
            json!({ "name": "x", "regions": ["a b"] }),
            json!({ "name": "x", "plans": ["a b"] }),
        ] {
            assert!(check_body(&mut body(bad.clone())).is_err(), "{bad}");
        }
    }

    fn principal() -> Principal {
        Principal {
            actor: "user:test".into(),
            kind: "session",
            key_id: None,
            default_ns: None,
            default_env: None,
            tags: None,
            user: None,
            owner_id: None,
            perms: crate::auth::Perms::full(),
            admin: true,
        }
    }

    fn items(v: serde_json::Value) -> Vec<Body> {
        serde_json::from_value(v).unwrap()
    }

    #[tokio::test]
    async fn import_is_all_or_nothing_and_round_trips() {
        let c = setup().await;
        let p = principal();
        let doc = json!([
            { "name": "eu", "countries": ["DE", "FR"] },
            { "name": "not-us", "countries": ["US"], "negate": true },
            { "name": "eu-paid", "plans": ["pro"], "segments": ["eu"] },
        ]);
        // dry run reports and writes nothing
        let d = apply(&c, &p, "default", items(doc.clone()), false, true)
            .await
            .unwrap();
        assert_eq!(d.created.len(), 3);
        assert!(load_all(&c, "default").await.unwrap().is_empty());
        // a nested segment may come before the one it nests in the same import
        let r = apply(&c, &p, "default", items(doc.clone()), false, false)
            .await
            .unwrap();
        assert_eq!(r.written.len(), 3);
        let all = load_all(&c, "default").await.unwrap();
        assert!(all["not-us"].def.negate && all["eu-paid"].def.segments == ["eu"]);
        // importing again skips, unless overwrite
        let again = apply(&c, &p, "default", items(doc.clone()), false, false)
            .await
            .unwrap();
        assert_eq!((again.skipped.len(), again.written.len()), (3, 0));
        let over = apply(
            &c,
            &p,
            "default",
            items(json!([{ "name": "eu", "countries": ["IT"] }])),
            true,
            false,
        )
        .await
        .unwrap();
        assert_eq!(over.updated, ["eu"]);
        assert_eq!(
            load_all(&c, "default").await.unwrap()["eu"].def.countries,
            ["IT"]
        );
        // a loop, an unknown nested name and a reserved name each refuse the whole batch
        for bad in [
            json!([{ "name": "eu", "countries": ["IT"], "segments": ["eu-paid"] }]),
            json!([{ "name": "x", "segments": ["gone"] }, { "name": "y", "countries": ["DE"] }]),
            json!([{ "name": "export", "countries": ["DE"] }]),
            json!([{ "name": "y", "countries": ["DE"] }, { "name": "y", "countries": ["FR"] }]),
        ] {
            assert!(
                apply(&c, &p, "default", items(bad.clone()), true, false)
                    .await
                    .is_err(),
                "{bad}"
            );
        }
        let after = load_all(&c, "default").await.unwrap();
        assert_eq!(
            after.keys().collect::<Vec<_>>(),
            ["eu", "eu-paid", "not-us"]
        );
        assert_eq!(after["eu"].def.countries, ["IT"]);
        // audit rows exist for every change
        let mut r = c
            .query(
                "SELECT COUNT(*) FROM audit_log WHERE action LIKE 'segment.%'",
                (),
            )
            .await
            .unwrap();
        assert_eq!(r.next().await.unwrap().unwrap().get::<i64>(0).unwrap(), 4);
        // nested use is visible, for the delete guard
        assert_eq!(
            nested_usage(&c, "default", "eu").await.unwrap(),
            [("eu".into(), "eu-paid".into())]
        );
        assert!(
            nested_usage(&c, "default", "not-us")
                .await
                .unwrap()
                .is_empty()
        );
    }
}
