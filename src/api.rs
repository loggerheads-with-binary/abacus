use crate::{
    AppState,
    approvals::{self, Entry},
    auth::{self, authenticate, authenticate_eval},
    db::{self, Target},
    error::AppError,
    eval, keys,
    model::*,
    notice::{self, FlagChange, Notice, Resource},
    passkeys, schemas, tags, users,
};
use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Query, State},
    http::HeaderMap,
    routing::{get, post, put},
};
use chrono::Utc;
use libsql::{TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};

pub type R = Result<Json<Value>, AppError>;

pub fn router(s: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/v1/ping", get(ping))
        // embedded at compile time so the single binary can describe itself (rendered by the dashboard's API docs screen)
        .route("/openapi.yaml", get(openapi_spec))
        .route("/v1/namespaces", post(create_ns).get(list_ns))
        .route("/v1/environments", post(create_env).get(list_env))
        .route("/v1/environments/details", get(env_details))
        .route("/v1/environments/order", put(set_env_order))
        .route("/v1/environments/:name", put(update_env))
        .route(
            "/v1/namespaces/:ns/flags",
            post(create_flag).get(list_flags),
        )
        .route(
            "/v1/namespaces/:ns/flags/:key",
            get(get_flag).delete(delete_flag),
        )
        .route(
            "/v1/namespaces/:ns/flags/:key/envs/:env",
            get(get_config).put(put_config),
        )
        .route("/v1/namespaces/:ns/promote", post(promote))
        .route("/v1/evaluate", post(evaluate))
        .route("/v1/audit", get(audit_log))
        .merge(users::routes())
        .merge(passkeys::routes())
        .merge(keys::routes())
        .merge(approvals::routes())
        .merge(crate::accesslog::routes())
        .merge(schemas::routes())
        .merge(crate::segments::routes())
        .merge(tags::routes())
        .merge(crate::geo::routes())
        .merge(crate::plans::routes())
        .merge(crate::versions::routes())
        .merge(crate::system::routes())
        .merge(crate::notice::routes())
        .with_state(s)
        .layer(axum::middleware::from_fn(stamp_ip))
}
/// Records the caller's address in a header for `authenticate` (IP allow-lists), replacing anything the client sent.
async fn stamp_ip(
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let ip = req
        .extensions()
        .get::<ConnectInfo<std::net::SocketAddr>>()
        .map(|c| crate::accesslog::client_ip(req.headers(), c.0));
    req.headers_mut().remove(auth::IP_HEADER);
    if let Some(v) = ip.and_then(|ip| axum::http::HeaderValue::from_str(&ip).ok()) {
        req.headers_mut().insert(auth::IP_HEADER, v);
    }
    next.run(req).await
}

/// Liveness plus a database round trip: 503 when the database cannot answer.
async fn healthz(State(s): State<AppState>) -> Result<&'static str, axum::http::StatusCode> {
    let down = |_| axum::http::StatusCode::SERVICE_UNAVAILABLE;
    let c = db::connect(&s.db).await.map_err(down)?;
    c.query("SELECT 1", ())
        .await
        .map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)?;
    Ok("ok")
}

/// Tells a client whether its key works. Every way a key can fail (unknown, revoked, expired, deleted, its
/// parent or owner gone, caller address not allowed, no token) gives the same 401, so the answer cannot be
/// used to learn which keys exist. Success returns nothing about the key.
async fn ping(State(s): State<AppState>, h: HeaderMap) -> axum::response::Response {
    ping_response(auth::authenticate_any(&s, &h).await)
}
fn ping_response<T>(r: Result<T, AppError>) -> axum::response::Response {
    use axum::response::IntoResponse;
    match r {
        Ok(_) => Json(json!({ "status": "ok" })).into_response(),
        Err(AppError::Unauthorized | AppError::Denied(_)) => (
            axum::http::StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "key does not exist" })),
        )
            .into_response(),
        Err(e) => e.into_response(),
    }
}
pub fn bad(m: &str) -> AppError {
    AppError::BadRequest(m.into())
}

pub fn forbid_unless(ok: bool) -> Result<(), AppError> {
    if ok { Ok(()) } else { Err(AppError::Forbidden) }
}

// ---------- namespaces & environments ----------

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

async fn create_named(s: AppState, h: HeaderMap, b: NameBody, table: &'static str) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    if !valid_name(&b.name) {
        return Err(bad("name must be 1-64 chars of a-z 0-9 - _ ."));
    }
    let c = db::connect(&s.db).await?;
    let owner = p
        .owner_id
        .clone()
        .map_or(libsql::Value::Null, libsql::Value::Text);
    c.execute(
        &format!("INSERT INTO {table}(name, created_at, created_by) VALUES (?1, ?2, ?3)"),
        params![b.name.as_str(), Utc::now().to_rfc3339(), owner],
    )
    .await?;
    let t = if table == "namespaces" {
        Target {
            ns: Some(&b.name),
            ..Default::default()
        }
    } else {
        Target {
            env: Some(&b.name),
            ..Default::default()
        }
    };
    db::audit(&c, &p.actor, &format!("{table}.create"), t, None, None).await?;
    let kind = if table == "namespaces" {
        "namespace"
    } else {
        "environment"
    };
    notice::send(
        &s,
        &c,
        Notice::ResourceSaved(Resource {
            kind,
            name: b.name.clone(),
            scope: None,
            created: true,
            by: p.actor.clone(),
            by_id: p.owner_id.clone(),
            created_by: p.owner_id.clone(),
        }),
    )
    .await;
    Ok(Json(json!({ "name": b.name })))
}

async fn list_named(s: AppState, h: HeaderMap, table: &'static str) -> R {
    let p = authenticate(&s, &h).await?;
    let scope = if table == "namespaces" {
        &p.perms.namespaces
    } else {
        &p.perms.environments
    };
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            &format!(
                "SELECT name FROM {table} ORDER BY {}",
                if table == "environments" {
                    "position, name"
                } else {
                    "name"
                }
            ),
            (),
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        let n = db::s(&r, 0)?;
        if auth::covers(scope, &n) {
            out.push(n);
        }
    }
    Ok(Json(json!(out)))
}

async fn create_ns(State(s): State<AppState>, h: HeaderMap, Json(b): Json<NameBody>) -> R {
    create_named(s, h, b, "namespaces").await
}
#[derive(Deserialize)]
struct EnvBody {
    name: String,
    color: Option<String>,
    required_approvals: Option<i64>,
    approvers: Option<Vec<String>>,
    #[serde(flatten)]
    rules: Rules,
}

/// Promotion pipeline rules, shared by create and update. Absent = unchanged (create: permissive default).
#[derive(Deserialize, Default)]
struct Rules {
    /// false = no direct edits, configs arrive only by promotion.
    direct_writes: Option<bool>,
    /// Environments this one may be promoted into; `["*"]` = any.
    promotes_to: Option<Vec<String>>,
    /// Environments whose configs may be copied into this one (e.g. uat into dev).
    copy_from: Option<Vec<String>>,
}

impl Rules {
    async fn check(&self, c: &libsql::Connection, me: &str) -> Result<(), AppError> {
        for (what, list, star) in [
            ("promotes_to", &self.promotes_to, true),
            ("copy_from", &self.copy_from, false),
        ] {
            for e in list.iter().flatten() {
                if e == me {
                    return Err(bad(&format!("{what}: an environment cannot list itself")));
                }
                if !(star && e == "*") && !db::exists(c, "environments", e).await? {
                    return Err(bad(&format!("{what}: environment '{e}' does not exist")));
                }
            }
        }
        Ok(())
    }
}

/// Promotion `from` -> `to` is allowed if `from` lists `to` as a target, or `to` accepts copies from `from`.
fn promotion_allowed(
    from: &str,
    from_rules: &db::EnvRules,
    to: &str,
    to_rules: &db::EnvRules,
) -> bool {
    auth::covers(&from_rules.promotes_to, to) || to_rules.copy_from.iter().any(|e| e == from)
}

pub fn check_color(c: &Option<String>) -> Result<(), AppError> {
    match c {
        Some(c)
            if !(c.len() == 7
                && c.starts_with('#')
                && c[1..].chars().all(|x| x.is_ascii_hexdigit())) =>
        {
            Err(bad("color must look like #1a2b3c"))
        }
        _ => Ok(()),
    }
}

fn check_required(n: Option<i64>) -> Result<(), AppError> {
    match n {
        Some(n) if !(0..=10).contains(&n) => Err(bad("required_approvals must be 0 to 10")),
        _ => Ok(()),
    }
}

/// Approvers must be existing users, and enough of them must exist to ever reach `required`.
async fn check_approvers(
    c: &libsql::Connection,
    approvers: &Option<Vec<String>>,
    required: i64,
) -> Result<(), AppError> {
    let Some(list) = approvers else { return Ok(()) };
    let mut uniq = list.clone();
    uniq.sort();
    uniq.dedup();
    for u in &uniq {
        if auth::find_user(c, "username", u).await?.is_none() {
            return Err(bad(&format!("approver '{u}' is not a user")));
        }
    }
    if (uniq.len() as i64) < required {
        return Err(bad("name at least as many approvers as required_approvals"));
    }
    Ok(())
}

async fn create_env(State(s): State<AppState>, h: HeaderMap, Json(b): Json<EnvBody>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    if !valid_name(&b.name) {
        return Err(bad("name must be 1-64 chars of a-z 0-9 - _ ."));
    }
    check_color(&b.color)?;
    check_required(b.required_approvals)?;
    let c = db::connect(&s.db).await?;
    let required = b.required_approvals.unwrap_or(0);
    let approvers = Some(b.approvers.clone().unwrap_or_default());
    check_approvers(&c, &approvers, required).await?;
    b.rules.check(&c, &b.name).await?;
    let (direct, promotes_to, copy_from) = (
        b.rules.direct_writes.unwrap_or(true),
        b.rules
            .promotes_to
            .clone()
            .unwrap_or_else(|| vec!["*".into()]),
        b.rules.copy_from.clone().unwrap_or_default(),
    );
    c.execute(
        "INSERT INTO environments(name, created_at, position, color, required_approvals, approvers, direct_writes, promotes_to, copy_from, created_by)
         VALUES (?1, ?2, (SELECT COALESCE(MAX(position) + 1, 0) FROM environments), ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![b.name.as_str(), Utc::now().to_rfc3339(), b.color.clone().map_or(libsql::Value::Null, libsql::Value::Text), required, serde_json::to_string(&approvers)?, direct as i64, serde_json::to_string(&promotes_to)?, serde_json::to_string(&copy_from)?, p.owner_id.clone().map_or(libsql::Value::Null, libsql::Value::Text)],
    )
    .await?;
    db::audit(&c, &p.actor, "environments.create", Target { env: Some(&b.name), ..Default::default() }, None, Some(&json!({ "color": b.color, "required_approvals": required, "approvers": approvers, "direct_writes": direct, "promotes_to": promotes_to, "copy_from": copy_from }))).await?;
    notice::send(
        &s,
        &c,
        Notice::ResourceSaved(Resource {
            kind: "environment",
            name: b.name.clone(),
            scope: None,
            created: true,
            by: p.actor.clone(),
            by_id: p.owner_id.clone(),
            created_by: p.owner_id.clone(),
        }),
    )
    .await;
    Ok(Json(json!({ "name": b.name })))
}

/// The pipeline: environments in order, with colour and approval policy, limited to the ones the caller can see.
async fn env_details(State(s): State<AppState>, h: HeaderMap) -> R {
    let p = authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let mut rows = c.query("SELECT name, color, required_approvals, position, approvers, direct_writes, promotes_to, copy_from FROM environments ORDER BY position, name", ()).await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        let n = db::s(&r, 0)?;
        if auth::covers(&p.perms.environments, &n) {
            out.push(json!({ "name": n, "color": db::opt(&r, 1), "required_approvals": r.get::<i64>(2)?, "position": r.get::<i64>(3)?, "approvers": serde_json::from_str::<Vec<String>>(&db::s(&r, 4)?)?, "direct_writes": r.get::<i64>(5)? != 0, "promotes_to": serde_json::from_str::<Vec<String>>(&db::s(&r, 6)?)?, "copy_from": serde_json::from_str::<Vec<String>>(&db::s(&r, 7)?)? }));
        }
    }
    Ok(Json(json!(out)))
}

#[derive(Deserialize)]
struct EnvPatch {
    /// Present = set (empty string clears back to automatic); absent = unchanged.
    color: Option<String>,
    required_approvals: Option<i64>,
    approvers: Option<Vec<String>>,
    #[serde(flatten)]
    rules: Rules,
}

async fn update_env(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(name): Path<String>,
    Json(b): Json<EnvPatch>,
) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    let color = b.color.clone().filter(|c| !c.is_empty());
    check_color(&color)?;
    check_required(b.required_approvals)?;
    let c = db::connect(&s.db).await?;
    if !db::exists(&c, "environments", &name).await? {
        return Err(AppError::NotFound("environment not found".into()));
    }
    // validate against the effective values after this patch
    let req = match b.required_approvals {
        Some(n) => n,
        None => db::env_required(&c, &name).await?,
    };
    let approvers = match &b.approvers {
        Some(a) => Some(a.clone()),
        None if b.required_approvals.is_some() => Some(db::env_approvers(&c, &name).await?),
        None => None,
    };
    check_approvers(&c, &approvers, req).await?;
    b.rules.check(&c, &name).await?;
    if let Some(d) = b.rules.direct_writes {
        c.execute(
            "UPDATE environments SET direct_writes = ?1 WHERE name = ?2",
            params![d as i64, name.as_str()],
        )
        .await?;
    }
    if let Some(l) = &b.rules.promotes_to {
        c.execute(
            "UPDATE environments SET promotes_to = ?1 WHERE name = ?2",
            params![serde_json::to_string(l)?, name.as_str()],
        )
        .await?;
    }
    if let Some(l) = &b.rules.copy_from {
        c.execute(
            "UPDATE environments SET copy_from = ?1 WHERE name = ?2",
            params![serde_json::to_string(l)?, name.as_str()],
        )
        .await?;
    }
    if let Some(a) = &b.approvers {
        c.execute(
            "UPDATE environments SET approvers = ?1 WHERE name = ?2",
            params![serde_json::to_string(a)?, name.as_str()],
        )
        .await?;
    }
    if b.color.is_some() {
        c.execute(
            "UPDATE environments SET color = ?1 WHERE name = ?2",
            params![
                color
                    .clone()
                    .map_or(libsql::Value::Null, libsql::Value::Text),
                name.as_str()
            ],
        )
        .await?;
    }
    if let Some(n) = b.required_approvals {
        c.execute(
            "UPDATE environments SET required_approvals = ?1 WHERE name = ?2",
            params![n, name.as_str()],
        )
        .await?;
    }
    c.execute(
        "UPDATE environments SET updated_by = ?1 WHERE name = ?2",
        params![
            p.owner_id
                .clone()
                .map_or(libsql::Value::Null, libsql::Value::Text),
            name.as_str()
        ],
    )
    .await?;
    db::audit(&c, &p.actor, "environments.update", Target { env: Some(&name), ..Default::default() }, None, Some(&json!({ "color": b.color, "required_approvals": b.required_approvals, "approvers": b.approvers, "direct_writes": b.rules.direct_writes, "promotes_to": b.rules.promotes_to, "copy_from": b.rules.copy_from }))).await?;
    let created_by = db::opt(
        &c.query(
            "SELECT created_by FROM environments WHERE name = ?1",
            params![name.as_str()],
        )
        .await?
        .next()
        .await?
        .ok_or_else(|| AppError::Internal("environment vanished".into()))?,
        0,
    );
    notice::send(
        &s,
        &c,
        Notice::ResourceSaved(Resource {
            kind: "environment",
            name: name.clone(),
            scope: None,
            created: false,
            by: p.actor.clone(),
            by_id: p.owner_id.clone(),
            created_by,
        }),
    )
    .await;
    Ok(Json(json!({ "name": name })))
}

#[derive(Deserialize)]
struct OrderBody {
    order: Vec<String>,
}

/// Sets the whole pipeline order at once. Must list every environment exactly once.
async fn set_env_order(State(s): State<AppState>, h: HeaderMap, Json(b): Json<OrderBody>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    let c = db::connect(&s.db).await?;
    let mut rows = c.query("SELECT name FROM environments", ()).await?;
    let mut have = vec![];
    while let Some(r) = rows.next().await? {
        have.push(db::s(&r, 0)?);
    }
    let mut want = b.order.clone();
    want.sort();
    have.sort();
    if want != have {
        return Err(bad("order must list every environment exactly once"));
    }
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    for (i, n) in b.order.iter().enumerate() {
        tx.execute(
            "UPDATE environments SET position = ?1 WHERE name = ?2",
            params![i as i64, n.as_str()],
        )
        .await?;
    }
    db::audit(
        &tx,
        &p.actor,
        "environments.reorder",
        Target::default(),
        None,
        Some(&json!(b.order)),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "order": b.order })))
}
async fn list_ns(State(s): State<AppState>, h: HeaderMap) -> R {
    list_named(s, h, "namespaces").await
}
async fn list_env(State(s): State<AppState>, h: HeaderMap) -> R {
    list_named(s, h, "environments").await
}

// ---------- flags ----------

#[derive(Deserialize)]
struct FlagBody {
    key: String,
    kind: Kind,
    #[serde(default)]
    description: String,
    /// Multivariate only (>= 2). Boolean flags always get true/false.
    #[serde(default)]
    variants: Vec<Variant>,
    /// Multivariate only: id of a named JSON Schema every variant value must match.
    schema_id: Option<String>,
    /// Free-form labels; unknown names are created. Max 10.
    #[serde(default)]
    tags: Vec<String>,
    /// Optional Tabler icon name; the UI picks a default by kind.
    icon: Option<String>,
}

async fn create_flag(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(ns): Path<String>,
    Json(b): Json<FlagBody>,
) -> R {
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_write(&ns, None))?;
    if !valid_name(&b.key) {
        return Err(bad("key must be 1-64 chars of a-z 0-9 - _ ."));
    }
    let variants = match b.kind {
        Kind::Boolean => boolean_variants(),
        Kind::Multivariate => {
            let mut keys: Vec<&str> = b.variants.iter().map(|v| v.key.as_str()).collect();
            keys.sort();
            if b.variants.len() < 2
                || keys.iter().any(|k| k.is_empty())
                || keys.windows(2).any(|w| w[0] == w[1])
            {
                return Err(bad(
                    "multivariate flags need >= 2 variants with unique, non-empty keys",
                ));
            }
            b.variants.clone()
        }
    };
    let tags = tags::clean(&b.tags)?;
    if b.icon.as_deref().is_some_and(|i| !valid_icon(i)) {
        return Err(bad("icon must be 1-32 chars of a-z 0-9 -"));
    }
    let c = db::connect(&s.db).await?;
    if let Some(id) = &b.schema_id {
        if b.kind != Kind::Multivariate {
            return Err(bad("only multivariate flags can use a schema"));
        }
        schemas::check_values(&schemas::load(&c, id).await?, &variants)?;
    }
    // a flag name means one kind everywhere: clients ask for boolean or A/B by name
    let mut clash = c
        .query(
            "SELECT namespace FROM flags WHERE flag_key = ?1 AND kind <> ?2 LIMIT 1",
            params![b.key.as_str(), db::kind_str(b.kind)],
        )
        .await?;
    if let Some(r) = clash.next().await? {
        return Err(AppError::Conflict(format!(
            "'{}' is already a flag of the other kind in namespace '{}'; a name cannot be both boolean and A/B",
            b.key,
            db::s(&r, 0)?
        )));
    }
    drop(clash);
    let owner = p
        .owner_id
        .clone()
        .map_or(libsql::Value::Null, libsql::Value::Text);
    c.execute(
        "INSERT INTO flags(namespace, flag_key, kind, description, variants, created_at, schema_id, created_by, updated_by, icon) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8,?9)",
        params![ns.as_str(), b.key.as_str(), db::kind_str(b.kind), b.description.as_str(), serde_json::to_string(&variants)?, Utc::now().to_rfc3339(), b.schema_id.clone().map_or(libsql::Value::Null, libsql::Value::Text), owner, b.icon.clone().map_or(libsql::Value::Null, libsql::Value::Text)],
    )
    .await?;
    tags::set(&c, &ns, &b.key, &tags, p.owner_id.as_deref()).await?;
    db::audit(&c, &p.actor, "flag.create", Target { ns: Some(&ns), flag: Some(&b.key), env: None }, None, Some(&json!({ "kind": b.kind, "variants": variants, "schema_id": b.schema_id, "tags": tags }))).await?;
    notice::send(
        &s,
        &c,
        Notice::ResourceSaved(Resource {
            kind: "flag",
            name: b.key.clone(),
            scope: Some(ns.clone()),
            created: true,
            by: p.actor.clone(),
            by_id: p.owner_id.clone(),
            created_by: p.owner_id.clone(),
        }),
    )
    .await;
    s.cache
        .put_flag(&Flag {
            namespace: ns.clone(),
            key: b.key.clone(),
            kind: b.kind,
            description: b.description.clone(),
            variants: variants.clone(),
            icon: b.icon.clone(),
        })
        .await;
    Ok(Json(
        json!({ "namespace": ns, "key": b.key, "kind": b.kind, "description": b.description, "variants": variants, "schema_id": b.schema_id, "tags": tags, "icon": b.icon }),
    ))
}

/// The cached flag plus its tags (tags are not cached: they change independently of the flag).
fn with_tags(f: &Flag, tags: Vec<String>) -> Value {
    let mut v = json!(f);
    v["tags"] = json!(tags);
    v
}

#[derive(Deserialize, Default)]
struct FlagListQ {
    /// Environment that `state` and the `updated` sort refer to.
    env: Option<String>,
    /// on | off | unset (no config in `env`); needs `env`.
    state: Option<String>,
    /// Case-insensitive match on key, description and tags.
    q: Option<String>,
    kind: Option<String>,
    /// Comma-separated tag names.
    tags: Option<String>,
    /// `any` (default) or `all` of `tags`.
    tag_mode: Option<String>,
    /// key (default) | -key | created | -created | updated | -updated
    sort: Option<String>,
    page: Option<i64>,
    per_page: Option<i64>,
}
async fn list_flags(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(ns): Path<String>,
    Query(f): Query<FlagListQ>,
) -> R {
    use libsql::Value as V;
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_read(&ns, None))?;
    if let Some(env) = f.env.as_deref() {
        forbid_unless(p.can_read(&ns, Some(env)))?;
    }
    let mut args: Vec<V> = vec![V::Text(ns.clone())];
    let mut w = String::from("f.namespace = ?");
    match f.kind.as_deref() {
        None | Some("") => {}
        Some(k @ ("boolean" | "multivariate")) => {
            w += " AND f.kind = ?";
            args.push(V::Text(k.into()));
        }
        _ => return Err(bad("kind must be boolean or multivariate")),
    }
    if let Some(q) = f.q.as_deref().filter(|q| !q.trim().is_empty()) {
        let pat = crate::paging::like(q);
        w += " AND (lower(f.flag_key) LIKE ? ESCAPE '\\' OR lower(f.description) LIKE ? ESCAPE '\\' OR EXISTS (SELECT 1 FROM flag_tags t WHERE t.namespace = f.namespace AND t.flag_key = f.flag_key AND t.tag LIKE ? ESCAPE '\\'))";
        args.extend([V::Text(pat.clone()), V::Text(pat.clone()), V::Text(pat)]);
    }
    let tag_list: Vec<String> = f
        .tags
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(String::from)
        .collect();
    if !tag_list.is_empty() {
        let all = match f.tag_mode.as_deref() {
            None | Some("any") => false,
            Some("all") => true,
            _ => return Err(bad("tag_mode must be any or all")),
        };
        let mut uniq = tag_list.clone();
        uniq.sort();
        uniq.dedup();
        let n = uniq.len() as i64;
        w += " AND (SELECT COUNT(DISTINCT t.tag) FROM flag_tags t WHERE t.namespace = f.namespace AND t.flag_key = f.flag_key AND t.tag IN (SELECT value FROM json_each(?))) ";
        w += if all { "= ?" } else { ">= ?" };
        args.push(V::Text(json!(uniq).to_string()));
        args.push(V::Integer(if all { n } else { 1 }));
    }
    match (f.state.as_deref(), f.env.as_deref()) {
        (None | Some(""), _) => {}
        (Some(st @ ("on" | "off" | "unset")), Some(env)) => {
            let cond = "SELECT 1 FROM flag_configs c WHERE c.namespace = f.namespace AND c.flag_key = f.flag_key AND c.env = ?";
            match st {
                "unset" => w += &format!(" AND NOT EXISTS ({cond})"),
                _ => {
                    w += &format!(
                        " AND EXISTS ({cond} AND COALESCE(json_extract(c.config, '$.enabled'), 1) = {})",
                        if st == "on" { 1 } else { 0 }
                    )
                }
            }
            args.push(V::Text(env.into()));
        }
        (Some("on" | "off" | "unset"), None) => return Err(bad("state needs env")),
        _ => return Err(bad("state must be on, off or unset")),
    }
    // sort: the dashboard's "recently updated" is the last config change, in `env` when given, else anywhere
    let sort = f.sort.as_deref().unwrap_or("key");
    let (col, dir) = match sort.strip_prefix('-') {
        Some(c) => (c, "DESC"),
        None => (sort, "ASC"),
    };
    let mut order_args: Vec<V> = vec![];
    let order = match col {
        "key" => format!("f.flag_key {dir}"),
        "created" => format!("f.created_at {dir}, f.flag_key ASC"),
        "updated" => {
            let mut e = String::new();
            if let Some(env) = f.env.as_deref() {
                e = " AND c.env = ?".into();
                order_args.push(V::Text(env.into()));
            }
            format!(
                "(SELECT MAX(c.updated_at) FROM flag_configs c WHERE c.namespace = f.namespace AND c.flag_key = f.flag_key{e}) {dir}, f.flag_key ASC"
            )
        }
        _ => {
            return Err(bad(
                "sort must be key, created or updated, optionally prefixed with -",
            ));
        }
    };
    let c = db::connect(&s.db).await?;
    let paging = crate::paging::Paging::new(f.page, f.per_page);
    let mut total = 0;
    if paging.is_some() {
        let mut r = c
            .query(
                &format!("SELECT COUNT(*) FROM flags f WHERE {w}"),
                args.clone(),
            )
            .await?;
        total = r.next().await?.map_or(Ok(0), |r| r.get::<i64>(0))?;
    }
    let mut sql = format!("SELECT f.flag_key FROM flags f WHERE {w} ORDER BY {order}");
    let mut q_args = args.clone();
    q_args.extend(order_args);
    if let Some(pg) = &paging {
        sql += " LIMIT ? OFFSET ?";
        q_args.push(V::Integer(pg.per_page));
        q_args.push(V::Integer(pg.offset()));
    }
    let mut rows = c.query(&sql, q_args).await?;
    let mut keys = vec![];
    while let Some(r) = rows.next().await? {
        keys.push(db::s(&r, 0)?);
    }
    let mut tagged = tags::for_namespace(&c, &ns).await?;
    // per-environment on/off for the flags on this page, so the list can show it without a request per flag
    let mut states: std::collections::HashMap<String, serde_json::Map<String, Value>> =
        Default::default();
    let mut rows = c
        .query(
            "SELECT flag_key, env, config FROM flag_configs WHERE namespace = ?1 AND flag_key IN (SELECT value FROM json_each(?2))",
            params![ns.as_str(), json!(keys).to_string()],
        )
        .await?;
    while let Some(r) = rows.next().await? {
        let env = db::s(&r, 1)?;
        if !p.can_read(&ns, Some(&env)) {
            continue;
        }
        let cfg = serde_json::from_str::<Value>(&db::s(&r, 2)?)?;
        let state = json!({ "enabled": cfg["enabled"].as_bool().unwrap_or(true), "strategy": cfg["strategy"]["type"] });
        states.entry(db::s(&r, 0)?).or_default().insert(env, state);
    }
    let mut out = vec![];
    for k in keys {
        if let Some(fl) = s.cache.flag(&s.db, &ns, &k).await? {
            let mut v = with_tags(&fl, tagged.remove(&k).unwrap_or_default());
            v["states"] = json!(states.remove(&k).unwrap_or_default());
            out.push(v);
        }
    }
    Ok(Json(match paging {
        Some(pg) => pg.envelope(out, total),
        None => json!(out),
    }))
}
async fn get_flag(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key)): Path<(String, String)>,
) -> R {
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_read(&ns, None))?;
    let c = db::connect(&s.db).await?;
    let flag = s
        .cache
        .flag(&s.db, &ns, &key)
        .await?
        .ok_or_else(|| AppError::NotFound("flag not found".into()))?;
    let mut rows = c
        .query("SELECT env, version, config FROM flag_configs WHERE namespace = ?1 AND flag_key = ?2 ORDER BY env", params![ns.as_str(), key.as_str()])
        .await?;
    let mut envs = serde_json::Map::new();
    while let Some(r) = rows.next().await? {
        let env = db::s(&r, 0)?;
        if p.can_read(&ns, Some(&env)) {
            envs.insert(env, json!({ "version": r.get::<i64>(1)?, "config": serde_json::from_str::<Value>(&db::s(&r, 2)?)? }));
        }
    }
    let tags = tags::for_namespace(&c, &ns)
        .await?
        .remove(&key)
        .unwrap_or_default();
    Ok(Json(
        json!({ "flag": with_tags(&flag, tags), "schema_id": schemas::for_flag(&c, &ns, &key).await?, "environments": envs }),
    ))
}

async fn delete_flag(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key)): Path<(String, String)>,
) -> R {
    let p = authenticate(&s, &h).await?;
    // deleting a flag drops its configs in every environment, so the key must cover all of them
    forbid_unless(p.can_write(&ns, Some("*")))?;
    if !p.perms.approval_envs.is_empty() {
        return Err(AppError::Denied(
            "deleting a flag bypasses approvals; ask someone without approval requirements".into(),
        ));
    }
    let c = db::connect(&s.db).await?;
    let created_by = db::flag_created_by(&c, &ns, &key).await?;
    let n = c
        .execute(
            "DELETE FROM flags WHERE namespace = ?1 AND flag_key = ?2",
            params![ns.as_str(), key.as_str()],
        )
        .await?;
    if n == 0 {
        return Err(AppError::NotFound("flag not found".into()));
    }
    db::audit(
        &c,
        &p.actor,
        "flag.delete",
        Target {
            ns: Some(&ns),
            flag: Some(&key),
            env: None,
        },
        None,
        None,
    )
    .await?;
    notice::send(
        &s,
        &c,
        Notice::FlagDeleted(FlagChange {
            ns: ns.clone(),
            key: key.clone(),
            env: None,
            enabled: None,
            by: p.actor.clone(),
            by_id: p.owner_id.clone(),
            created_by,
        }),
    )
    .await;
    s.cache.drop_flag(&ns, &key).await;
    Ok(Json(json!({ "deleted": key })))
}

// ---------- per-environment config ----------

async fn get_config(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key, env)): Path<(String, String, String)>,
) -> R {
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_read(&ns, Some(&env)))?;
    let (version, config) = s
        .cache
        .config(&s.db, &ns, &key, &env)
        .await?
        .ok_or_else(|| AppError::NotFound("no config for this flag in this environment".into()))?;
    Ok(Json(json!({ "version": version, "config": config })))
}

#[derive(Deserialize)]
struct PutBody {
    config: EnvConfig,
    /// Optimistic concurrency: 0 = must not exist yet, n = current version must be n. Omit to overwrite.
    if_version: Option<i64>,
}

async fn put_config(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((ns, key, env)): Path<(String, String, String)>,
    Json(b): Json<PutBody>,
) -> R {
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_write(&ns, Some(&env)))?;
    let c = db::connect(&s.db).await?;
    if p.needs_approval(&env) || db::env_required(&c, &env).await? > 0 {
        return Err(AppError::Denied(format!(
            "'{env}' requires approval: change it through promote instead"
        )));
    }
    if !db::env_rules(&c, &env).await?.direct_writes {
        return Err(AppError::Denied(format!(
            "'{env}' does not allow direct edits: change it through promote instead"
        )));
    }
    let flag = s
        .cache
        .flag(&s.db, &ns, &key)
        .await?
        .ok_or_else(|| AppError::NotFound("flag not found".into()))?;
    if !db::exists(&c, "environments", &env).await? {
        return Err(AppError::NotFound("environment not found".into()));
    }
    b.config.validate(&flag).map_err(AppError::BadRequest)?;
    crate::segments::check_refs(&c, &ns, &b.config).await?;
    crate::geo::check_refs(&c, &b.config).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    let before = db::get_config(&tx, &ns, &key, &env)
        .await?
        .map(|(_, cfg)| cfg);
    let (version, rev) =
        db::save_config(&tx, &ns, &key, &env, &b.config, b.if_version, &p.actor).await?;
    db::audit(
        &tx,
        &p.actor,
        "config.update",
        Target {
            ns: Some(&ns),
            flag: Some(&key),
            env: Some(&env),
        },
        Some(&json!(before)),
        Some(&json!(b.config)),
    )
    .await?;
    db::touch_flag(&tx, &ns, &key, p.owner_id.as_deref()).await?;
    tx.commit().await?;
    s.cache
        .put_config(&ns, &key, &env, version, rev, &b.config)
        .await;
    notify_config(&s, &c, &p, &ns, &key, &env, before.as_ref(), &b.config).await;
    Ok(Json(json!({ "version": version })))
}

#[derive(Deserialize)]
struct PromoteBody {
    from: String,
    to: String,
    /// Omit to promote every flag configured in `from`.
    flags: Option<Vec<String>>,
    #[serde(default)]
    dry_run: bool,
    /// Plain-text reason. Required when the promotion has to wait for approval.
    reason: Option<String>,
}

/// Which emails a config write needs: an enable/disable toggle (Some(new state)), and whether anything other than
/// the switch changed. A brand-new config counts as an update.
fn config_change(before: Option<&EnvConfig>, after: &EnvConfig) -> (Option<bool>, bool) {
    let Some(b) = before else { return (None, true) };
    let toggled = (b.enabled != after.enabled).then_some(after.enabled);
    let mut rest = b.clone();
    rest.enabled = after.enabled;
    (toggled, &rest != after)
}

/// Sends the flag emails for one config write that has already committed.
#[allow(clippy::too_many_arguments)]
pub async fn notify_config(
    s: &AppState,
    c: &libsql::Connection,
    p: &auth::Principal,
    ns: &str,
    key: &str,
    env: &str,
    before: Option<&EnvConfig>,
    after: &EnvConfig,
) {
    let (toggled, updated) = config_change(before, after);
    if toggled.is_none() && !updated {
        return;
    }
    let created_by = db::flag_created_by(c, ns, key).await.ok().flatten();
    let change = |enabled: Option<bool>| FlagChange {
        ns: ns.into(),
        key: key.into(),
        env: Some(env.into()),
        enabled,
        by: p.actor.clone(),
        by_id: p.owner_id.clone(),
        created_by: created_by.clone(),
    };
    if let Some(on) = toggled {
        notice::send(s, c, Notice::FlagToggled(change(Some(on)))).await;
    }
    if updated {
        notice::send(s, c, Notice::FlagConfigUpdated(change(None))).await;
    }
}

/// A promoted flag: its key, (version, rev), the new config and the one it replaced.
type Saved = (String, (i64, i64), EnvConfig, Option<EnvConfig>);

/// Copies configs from one environment to another. Use `dry_run` to preview the diff.
async fn promote(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(ns): Path<String>,
    Json(b): Json<PromoteBody>,
) -> R {
    let p = authenticate(&s, &h).await?;
    forbid_unless(p.can_read(&ns, Some(&b.from)) && p.can_write(&ns, Some(&b.to)))?;
    if b.from == b.to {
        return Err(bad("from and to must differ"));
    }
    let c = db::connect(&s.db).await?;
    for e in [&b.from, &b.to] {
        if !db::exists(&c, "environments", e).await? {
            return Err(AppError::NotFound(format!("environment '{e}' not found")));
        }
    }
    if !promotion_allowed(
        &b.from,
        &db::env_rules(&c, &b.from).await?,
        &b.to,
        &db::env_rules(&c, &b.to).await?,
    ) {
        return Err(AppError::Denied(format!(
            "the pipeline does not allow promoting '{}' into '{}'",
            b.from, b.to
        )));
    }
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    let mut rows = tx
        .query("SELECT flag_key, config FROM flag_configs WHERE namespace = ?1 AND env = ?2 ORDER BY flag_key", params![ns.as_str(), b.from.as_str()])
        .await?;
    let mut src: Vec<(String, EnvConfig)> = vec![];
    while let Some(r) = rows.next().await? {
        src.push((db::s(&r, 0)?, serde_json::from_str(&db::s(&r, 1)?)?));
    }
    if let Some(want) = &b.flags {
        if let Some(missing) = want.iter().find(|w| !src.iter().any(|(k, _)| k == *w)) {
            return Err(AppError::NotFound(format!(
                "flag '{missing}' has no config in '{}'",
                b.from
            )));
        }
        src.retain(|(k, _)| want.contains(k));
    }
    // steps needed: the environment's policy applies to everyone (admins included); a user-level
    // approval requirement on top of that means at least one approval
    let required = db::env_required(&tx, &b.to)
        .await?
        .max(i64::from(p.needs_approval(&b.to)));
    let needs_approval = required > 0;
    let mut held: Vec<Entry> = vec![];
    let mut saved: Vec<Saved> = vec![];
    let mut out = vec![];
    for (flag, cfg) in src {
        let before = db::get_config(&tx, &ns, &flag, &b.to).await?;
        let changed = before.as_ref().map(|(_, c)| c) != Some(&cfg);
        if changed && !b.dry_run {
            if needs_approval {
                held.push(Entry {
                    flag: flag.clone(),
                    expected_version: before.as_ref().map_or(0, |(v, _)| *v),
                    config: cfg.clone(),
                    rollback_to: None,
                });
            } else {
                let v = db::save_config(&tx, &ns, &flag, &b.to, &cfg, None, &p.actor).await?;
                db::touch_flag(&tx, &ns, &flag, p.owner_id.as_deref()).await?;
                saved.push((
                    flag.clone(),
                    v,
                    cfg.clone(),
                    before.as_ref().map(|(_, c)| c.clone()),
                ));
                let t = Target {
                    ns: Some(&ns),
                    flag: Some(&flag),
                    env: Some(&b.to),
                };
                db::audit(
                    &tx,
                    &p.actor,
                    &format!("config.promote:{}", b.from),
                    t,
                    Some(&json!(before.as_ref().map(|(_, c)| c))),
                    Some(&json!(cfg)),
                )
                .await?;
            }
        }
        out.push(json!({ "flag": flag, "changed": changed, "before": before.map(|(_, c)| c), "after": cfg }));
    }
    // nothing is applied for approval-gated targets: the changes wait as one request
    let pending = if held.is_empty() {
        None
    } else {
        let reason = approvals::clean_reason(
            b.reason.as_deref(),
            "a reason is required to request approval",
        )?;
        let id = approvals::create(&tx, &ns, &b.from, &b.to, &held, &p, &reason, required).await?;
        Some((
            id,
            reason,
            held.iter().map(|e| e.flag.clone()).collect::<Vec<_>>(),
        ))
    };
    let approval_id = pending.as_ref().map(|x| x.0.clone());
    tx.commit().await?;
    for (flag, (v, rev), cfg, _) in &saved {
        s.cache.put_config(&ns, flag, &b.to, *v, *rev, cfg).await;
    }
    for (flag, _, cfg, before) in &saved {
        notify_config(&s, &c, &p, &ns, flag, &b.to, before.as_ref(), cfg).await;
    }
    if let Some((id, reason, flags)) = pending {
        let a = notice::Approval {
            id,
            ns: ns.clone(),
            from: b.from.clone(),
            to: b.to.clone(),
            flags,
            reason,
            by: p.actor.clone(),
            requester_id: p.owner_id.clone(),
            outcome: "",
            rollback_to: None,
        };
        notice::send(&s, &c, Notice::ApprovalRequested(a)).await;
    }
    Ok(Json(
        json!({ "dry_run": b.dry_run, "pending_approval": approval_id, "required_approvals": required, "results": out }),
    ))
}

// ---------- evaluation ----------

fn default_ns() -> String {
    "default".into()
}

#[derive(Deserialize)]
struct EvalBody {
    /// Omitted = the key's default namespace, else `default`.
    namespace: Option<String>,
    /// Omitted = the key's default environment.
    environment: Option<String>,
    flag: String,
    /// Hash input for stickiness / rotation. Required by most strategies.
    subject_id: Option<String>,
    /// 1-based attempt counter. Required by rotation.
    attempt: Option<u32>,
    /// Targeting attributes: ISO 3166-1 country, opaque sub-country or provider region, plan name.
    country: Option<String>,
    region: Option<String>,
    plan: Option<String>,
    /// Opaque correlation id, echoed back and written to the logs.
    event_id: Option<String>,
    /// What the caller believes the flag is: `boolean` or `multivariate` (A/B). A mismatch is a 400.
    kind: Option<Kind>,
    /// Labels stored with the access log row, e.g. `["test"]`.
    #[serde(default)]
    tags: Vec<String>,
}

async fn evaluate(
    State(s): State<AppState>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    h: HeaderMap,
    Json(b): Json<EvalBody>,
) -> R {
    let p = authenticate_eval(&s, &h).await?;
    let namespace = b
        .namespace
        .clone()
        .or_else(|| p.default_ns.clone())
        .unwrap_or_else(default_ns);
    let environment = b
        .environment
        .clone()
        .or_else(|| p.default_env.clone())
        .ok_or_else(|| bad("environment is required: this key has no default environment"))?;
    forbid_unless(p.can_read(&namespace, Some(&environment)))?;
    crate::accesslog::check_tags(&b.tags)?;
    let (country, region, plan) =
        eval::attributes(b.country.as_deref(), b.region.as_deref(), b.plan.as_deref())?;
    // one canonical spelling per region, in rules, in the access log and in the analytics
    let geo = crate::geo::load(&s.db).await?;
    let region = region.map(|r| geo.canon(&r));
    let client = crate::accesslog::Client {
        name: crate::accesslog::client_name(&h),
        ip: crate::accesslog::client_ip(&h, peer),
        tags: b.tags.clone(),
    };
    // Calls that did not serve a variant are logged too: the caller is authorized, so these are real clients with a stale or wrong reference.
    let miss = |outcome: &'static str| {
        s.access.record(crate::accesslog::Entry {
            namespace: namespace.clone(),
            flag: b.flag.chars().take(200).collect(),
            env: environment.clone(),
            event_id: b.event_id.clone(),
            subject: b.subject_id.clone(),
            attempt: b.attempt.map(i64::from),
            variant: String::new(),
            value: "null".into(),
            reason: outcome.into(),
            version: 0,
            actor: p.actor.clone(),
            key_id: p.key_id.clone(),
            outcome,
            client: client.clone(),
            country: country.clone(),
            region: region.clone(),
            plan: plan.clone(),
        })
    };
    let Some(flag) = s.cache.flag(&s.db, &namespace, &b.flag).await? else {
        miss("unknown_flag");
        return Err(AppError::NotFound("flag not found".into()));
    };
    // Tag-limited keys see only flags tagged for them. A flag outside their tags answers like a missing one.
    if let Some(allowed) = &p.tags {
        let c = db::connect(&s.db).await?;
        let mut r = c
            .query(
                "SELECT 1 FROM flag_tags WHERE namespace = ?1 AND flag_key = ?2 AND tag IN (SELECT value FROM json_each(?3)) LIMIT 1",
                params![namespace.as_str(), b.flag.as_str(), serde_json::to_string(allowed)?],
            )
            .await?;
        if r.next().await?.is_none() {
            miss("unknown_flag");
            return Err(AppError::NotFound("flag not found".into()));
        }
    }
    if b.kind.is_some_and(|k| k != flag.kind) {
        miss("kind_mismatch");
        let (is, asked) = if flag.kind == Kind::Boolean {
            ("a boolean (true/false) flag", "multivariate (A/B)")
        } else {
            ("a multivariate (A/B) flag", "boolean")
        };
        return Err(bad(&format!(
            "'{}' is {is}, but the request asked for a {asked} flag",
            b.flag
        )));
    }
    let (version, cfg) = s
        .cache
        .config(&s.db, &namespace, &b.flag, &environment)
        .await?
        .ok_or_else(|| AppError::NotFound("flag has no config in this environment".into()))?;
    let segments = crate::segments::load_for(&s.cache, &s.db, &namespace, &cfg).await?;
    let ctx = eval::Ctx {
        segments: &segments,
        geo: &geo,
        subject_id: b.subject_id.as_deref(),
        attempt: b.attempt,
        country: country.as_deref(),
        region: region.as_deref(),
        plan: plan.as_deref(),
    };
    let out = eval::evaluate(&namespace, &b.flag, &cfg, &ctx, Utc::now())?;
    let value = flag
        .variants
        .iter()
        .find(|v| v.key == out.variant)
        .map(|v| v.value.clone())
        .ok_or_else(|| {
            AppError::Internal(format!("variant '{}' missing from flag", out.variant))
        })?;
    // The tracing line leaves subject_id out (may be PII); the access log keeps it per ABACUS_ACCESS_LOG_SUBJECTS (hashed by default).
    s.access.record(crate::accesslog::Entry {
        namespace: namespace.clone(),
        flag: b.flag.clone(),
        env: environment.clone(),
        event_id: b.event_id.clone(),
        subject: b.subject_id.clone(),
        attempt: b.attempt.map(i64::from),
        variant: out.variant.clone(),
        value: value.to_string(),
        reason: out.reason.to_string(),
        version,
        actor: p.actor.clone(),
        key_id: p.key_id.clone(),
        outcome: "ok",
        client,
        country,
        region,
        plan,
    });
    tracing::info!(event_id = b.event_id.as_deref(), namespace = %namespace, environment = %environment, flag = %b.flag, variant = %out.variant, reason = out.reason, version, "evaluated");
    Ok(Json(json!({
        "event_id": b.event_id, "namespace": namespace, "environment": environment, "flag": b.flag,
        "variant": out.variant, "value": value, "reason": out.reason, "rule": out.rule, "version": version,
    })))
}

// ---------- audit ----------

#[derive(Deserialize)]
struct AuditQ {
    namespace: Option<String>,
    /// Only this flag's entries (needs `namespace`).
    flag: Option<String>,
    /// Only this environment's entries, plus the flag-wide ones that name no environment (create, delete).
    env: Option<String>,
    /// Only this actor's entries.
    actor: Option<String>,
    /// Case-insensitive match on action, actor, namespace, flag and environment.
    q: Option<String>,
    /// -id (newest first, default) | id
    sort: Option<String>,
    /// Older, unpaged form: the newest N entries as a bare array.
    limit: Option<i64>,
    page: Option<i64>,
    per_page: Option<i64>,
}
async fn audit_log(State(s): State<AppState>, h: HeaderMap, Query(q): Query<AuditQ>) -> R {
    let p = authenticate(&s, &h).await?;
    match &q.namespace {
        Some(ns) => forbid_unless(p.can_read(ns, None))?,
        None => p.require_admin()?,
    }
    let order = match q.sort.as_deref().unwrap_or("-id") {
        "-id" => "DESC",
        "id" => "ASC",
        _ => return Err(bad("sort must be id or -id")),
    };
    let c = db::connect(&s.db).await?;
    let paging = crate::paging::Paging::new(q.page, q.per_page);
    let opt = |o: &Option<String>| {
        o.clone()
            .filter(|x| !x.is_empty())
            .map_or(libsql::Value::Null, libsql::Value::Text)
    };
    let filter = "FROM audit_log
             WHERE (?1 IS NULL OR namespace = ?1) AND (?2 IS NULL OR flag = ?2) AND (?3 IS NULL OR env = ?3 OR env IS NULL)
               AND (?4 IS NULL OR actor = ?4)
               AND lower(action || ' ' || actor || ' ' || coalesce(namespace, '') || ' ' || coalesce(flag, '') || ' ' || coalesce(env, '')) LIKE ?5 ESCAPE '\\'";
    let pat = crate::paging::like(q.q.as_deref().unwrap_or(""));
    let args = || {
        params![
            opt(&q.namespace),
            opt(&q.flag),
            opt(&q.env),
            opt(&q.actor),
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
    let page_sql = match &paging {
        Some(pg) => format!(" LIMIT {} OFFSET {}", pg.per_page, pg.offset()),
        None => format!(" LIMIT {}", q.limit.unwrap_or(100).clamp(1, 1000)),
    };
    let mut rows = c
        .query(&format!("SELECT id, ts, actor, action, namespace, flag, env, old_value, new_value {filter} ORDER BY id {order}{page_sql}"), args())
        .await?;
    let parse = |o: Option<String>| o.and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(json!({
            "id": r.get::<i64>(0)?, "ts": db::s(&r, 1)?, "actor": db::s(&r, 2)?, "action": db::s(&r, 3)?,
            "namespace": db::opt(&r, 4), "flag": db::opt(&r, 5), "env": db::opt(&r, 6),
            "old": parse(db::opt(&r, 7)), "new": parse(db::opt(&r, 8)),
        }));
    }
    Ok(Json(match paging {
        Some(pg) => pg.envelope(out, total),
        None => json!(out),
    }))
}
/// The spec compiled into the binary, with this deployment's public API URL as its server, so
/// "try it" calls the right host wherever the API is deployed.
async fn openapi_spec() -> impl axum::response::IntoResponse {
    let servers = match std::env::var("ABACUS_PUBLIC_API_URL") {
        Ok(u) if !u.is_empty() => format!(
            "servers: [{{url: {}}}]\n",
            serde_json::to_string(&u).unwrap_or_default()
        ),
        _ => String::new(),
    };
    (
        [(axum::http::header::CONTENT_TYPE, "application/yaml")],
        format!("{servers}{}", include_str!("../openapi.yaml")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn body(r: axum::response::Response) -> (u16, String) {
        let status = r.status().as_u16();
        let b = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        (status, String::from_utf8(b.to_vec()).unwrap())
    }
    #[tokio::test]
    async fn ping_gives_one_answer_for_every_bad_key() {
        let missing = body(ping_response::<()>(Err(AppError::Unauthorized))).await;
        let wrong_ip = body(ping_response::<()>(Err(AppError::Denied(
            "this API key cannot be used from your IP address".into(),
        ))))
        .await;
        assert_eq!(missing, (401, r#"{"error":"key does not exist"}"#.into()));
        assert_eq!(
            wrong_ip, missing,
            "an address restriction must not reveal the key"
        );
        assert_eq!(
            body(ping_response(Ok(()))).await,
            (200, r#"{"status":"ok"}"#.into())
        );
        assert_eq!(
            body(ping_response::<()>(Err(AppError::Internal("db".into()))))
                .await
                .0,
            500
        );
    }

    fn rules(to: &[&str], copy: &[&str]) -> db::EnvRules {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect();
        db::EnvRules {
            direct_writes: true,
            promotes_to: v(to),
            copy_from: v(copy),
        }
    }

    #[test]
    fn pipeline_rules() {
        let (dev, uat, prod) = (rules(&["uat"], &[]), rules(&["prod"], &[]), rules(&[], &[]));
        assert!(promotion_allowed("dev", &dev, "uat", &uat));
        assert!(
            !promotion_allowed("dev", &dev, "prod", &prod),
            "dev may not skip to prod"
        );
        assert!(
            !promotion_allowed("uat", &uat, "dev", &dev),
            "no copying down unless dev opts in"
        );
        let dev = rules(&["uat"], &["uat"]);
        assert!(
            promotion_allowed("uat", &uat, "dev", &dev),
            "dev accepts copies from uat"
        );
        assert!(
            !promotion_allowed("prod", &prod, "dev", &dev),
            "but not from prod"
        );
        assert!(
            promotion_allowed("dev", &rules(&["*"], &[]), "prod", &prod),
            "default is unrestricted"
        );
    }
}
