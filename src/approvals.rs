//! Promotions held for review. An environment with `required_approvals: N` (or a user whose `approval_envs`
//! covers it) cannot be written directly by anyone, admins included: promote creates a pending request, and
//! N distinct eligible users approve it. The requester may approve their own request if they are eligible.
//! Every request and every decision carries a plain-text reason, and each decision is one row in
//! `approval_decisions`. The request holds a snapshot of the configs and the target versions it was based on;
//! if the target moved in the meantime, the final approval fails with 409 and the request must be made again.

use crate::{
    AppState,
    api::R,
    auth::*,
    db::{self, Target},
    error::AppError,
    model::EnvConfig,
    notice::{self, Notice},
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
};
use libsql::{Connection, Row, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/approvals", get(list))
        .route("/v1/approvals/:id", get(get_one))
        .route("/v1/approvals/:id/approve", post(approve))
        .route("/v1/approvals/:id/reject", post(reject))
        .route("/v1/approvals/:id/cancel", post(cancel))
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Entry {
    pub flag: String,
    /// Version of the target config when requested; 0 = did not exist.
    pub expected_version: i64,
    pub config: EnvConfig,
    /// Rollback requests (`from == to`): the version being restored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollback_to: Option<i64>,
}

struct Approval {
    id: String,
    namespace: String,
    from_env: String,
    to_env: String,
    payload: Vec<Entry>,
    requested_by: String,
    requested_by_user: Option<String>,
    status: String,
    decided_by: Option<String>,
    decided_at: Option<String>,
    note: Option<String>,
    created_at: String,
    reason: String,
    required: i64,
}

const COLS: &str = "id, namespace, from_env, to_env, payload, requested_by, requested_by_user, status, decided_by, decided_at, note, created_at, reason, required";

fn from_row(r: &Row) -> Result<Approval, AppError> {
    Ok(Approval {
        id: db::s(r, 0)?,
        namespace: db::s(r, 1)?,
        from_env: db::s(r, 2)?,
        to_env: db::s(r, 3)?,
        payload: serde_json::from_str(&db::s(r, 4)?)?,
        requested_by: db::s(r, 5)?,
        requested_by_user: db::opt(r, 6),
        status: db::s(r, 7)?,
        decided_by: db::opt(r, 8),
        decided_at: db::opt(r, 9),
        note: db::opt(r, 10),
        created_at: db::s(r, 11)?,
        reason: db::s(r, 12)?,
        required: r.get::<i64>(13)?,
    })
}

impl Approval {
    async fn json(&self, c: &Connection) -> Result<Value, AppError> {
        // shortcut: one query per request (list is capped at 200), fine until lists get large
        let mut rows = c
            .query("SELECT decided_by, decision, reason, created_at FROM approval_decisions WHERE approval_id = ?1 ORDER BY created_at", params![self.id.as_str()])
            .await?;
        let mut decisions = vec![];
        while let Some(r) = rows.next().await? {
            decisions.push(json!({ "by": db::s(&r, 0)?, "decision": db::s(&r, 1)?, "reason": db::s(&r, 2)?, "at": db::s(&r, 3)? }));
        }
        let approved = decisions
            .iter()
            .filter(|d| d["decision"] == "approve")
            .count();
        Ok(json!({
            "id": self.id, "namespace": self.namespace, "from": self.from_env, "to": self.to_env, "status": self.status,
            "changes": self.payload, "requested_by": self.requested_by, "decided_by": self.decided_by,
            "decided_at": self.decided_at, "note": self.note, "created_at": self.created_at,
            "reason": self.reason, "required": self.required, "approved": approved, "decisions": decisions,
        }))
    }
}

/// The approval as seen by the notifications. `by` is whoever took this step.
fn notice_of(a: &Approval, by: &str, reason: &str, outcome: &'static str) -> notice::Approval {
    notice::Approval {
        id: a.id.clone(),
        ns: a.namespace.clone(),
        from: a.from_env.clone(),
        to: a.to_env.clone(),
        flags: a.payload.iter().map(|e| e.flag.clone()).collect(),
        reason: reason.into(),
        by: by.into(),
        requester_id: a.requested_by_user.clone(),
        outcome,
        rollback_to: a.payload.first().and_then(|e| e.rollback_to),
    }
}

impl Approval {
    fn is_rollback(&self) -> bool {
        self.from_env == self.to_env
    }
}

/// Reasons are plain text, required, trimmed, at most 1000 characters.
pub fn clean_reason(r: Option<&str>, missing: &str) -> Result<String, AppError> {
    let r = r.unwrap_or("").trim();
    if r.is_empty() {
        return Err(AppError::BadRequest(missing.into()));
    }
    if r.chars().count() > 1000 {
        return Err(AppError::BadRequest(
            "reason must be at most 1000 characters".into(),
        ));
    }
    Ok(r.to_string())
}

async fn load(c: &Connection, id: &str) -> Result<Approval, AppError> {
    let mut rows = c
        .query(
            &format!("SELECT {COLS} FROM approvals WHERE id = ?1"),
            params![id],
        )
        .await?;
    match rows.next().await? {
        Some(r) => from_row(&r),
        None => Err(AppError::NotFound("approval not found".into())),
    }
}

/// Called by promote. Records the request; nothing is applied until someone approves it.
#[allow(clippy::too_many_arguments)]
pub async fn create(
    c: &Connection,
    ns: &str,
    from: &str,
    to: &str,
    entries: &[Entry],
    p: &Principal,
    reason: &str,
    required: i64,
) -> Result<String, AppError> {
    let id = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO approvals(id, namespace, from_env, to_env, payload, requested_by, requested_by_user, created_at, reason, required) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![
            id.as_str(),
            ns,
            from,
            to,
            serde_json::to_string(entries)?,
            p.actor.as_str(),
            p.owner_id.clone().map_or(libsql::Value::Null, libsql::Value::Text),
            now_ms(),
            reason,
            required
        ],
    )
    .await?;
    let flags: Vec<&str> = entries.iter().map(|e| e.flag.as_str()).collect();
    db::audit(c, &p.actor, "approval.request", Target { ns: Some(ns), flag: None, env: Some(to) }, None, Some(&json!({ "id": id, "from": from, "flags": flags, "reason": reason, "required": required }))).await?;
    Ok(id)
}

/// Who may approve or reject: a user who could write to the target themselves without a user-level approval
/// requirement, and can see the source environment. The requester qualifies like anyone else.
/// On top of that the user must hold the RBAC `approve` flag and be named on the environment's approver list.
async fn can_decide(c: &Connection, p: &Principal, a: &Approval) -> Result<(), AppError> {
    let u = p.user()?;
    if !p.perms.approve || !db::env_approvers(c, &a.to_env).await?.contains(&u.username) {
        return Err(AppError::Denied(
            "you are not an approver for this environment".into(),
        ));
    }
    if !(p.can_write(&a.namespace, Some(&a.to_env))
        && p.can_read(&a.namespace, Some(&a.from_env))
        && !p.needs_approval(&a.to_env))
    {
        return Err(AppError::Denied(
            "you cannot decide promotions into this environment".into(),
        ));
    }
    Ok(())
}

fn pending(a: &Approval) -> Result<(), AppError> {
    if a.status == "pending" {
        Ok(())
    } else {
        Err(AppError::Conflict(format!(
            "request is already {}",
            a.status
        )))
    }
}

async fn finish(
    c: &Connection,
    a: &Approval,
    status: &str,
    by: &str,
    note: Option<&str>,
) -> Result<(), AppError> {
    let n = c
        .execute(
            "UPDATE approvals SET status = ?1, decided_by = ?2, decided_at = ?3, note = ?4 WHERE id = ?5 AND status = 'pending'",
            params![status, by, now_ms(), note.map_or(libsql::Value::Null, |n| libsql::Value::Text(n.into())), a.id.as_str()],
        )
        .await?;
    if n == 0 {
        return Err(AppError::Conflict(
            "request was decided concurrently".into(),
        ));
    }
    Ok(())
}

// ---------- read ----------

#[derive(Deserialize)]
struct Q {
    status: Option<String>,
    namespace: Option<String>,
    /// Case-insensitive match on namespace, environments and requester.
    q: Option<String>,
    page: Option<i64>,
    per_page: Option<i64>,
}

async fn list(State(s): State<AppState>, h: HeaderMap, Query(q): Query<Q>) -> R {
    let p = authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let opt = |o: Option<String>| o.map_or(libsql::Value::Null, libsql::Value::Text);
    let paging = crate::paging::Paging::new(q.page, q.per_page);
    // unpaged callers keep the old cap of 200; the permission filter runs below, so pages are cut after it
    let cap = if paging.is_some() { 5000 } else { 200 };
    let pat = crate::paging::like(q.q.as_deref().unwrap_or(""));
    let mut rows = c
        .query(
            &format!("SELECT {COLS} FROM approvals WHERE (?1 IS NULL OR status = ?1) AND (?2 IS NULL OR namespace = ?2) AND lower(namespace || ' ' || from_env || ' ' || to_env || ' ' || requested_by) LIKE ?3 ESCAPE '\\' ORDER BY created_at DESC LIMIT {cap}"),
            params![opt(q.status), opt(q.namespace), pat.as_str()],
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        let a = from_row(&r)?;
        if p.can_read(&a.namespace, Some(&a.to_env)) {
            out.push(a.json(&c).await?);
        }
    }
    Ok(Json(match paging {
        Some(pg) => pg.slice(out),
        None => json!(out),
    }))
}

async fn get_one(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let a = load(&c, &id).await?;
    if !p.can_read(&a.namespace, Some(&a.to_env)) {
        return Err(AppError::Forbidden);
    }
    Ok(Json(a.json(&c).await?))
}

// ---------- decide ----------

#[derive(Deserialize)]
struct Decision {
    /// Required. `note` is the older name and still works.
    #[serde(alias = "note")]
    reason: Option<String>,
}

/// One row per actor per request; a second decision from the same actor is a conflict.
async fn record(
    c: &Connection,
    a: &Approval,
    by: &str,
    decision: &str,
    reason: &str,
) -> Result<(), AppError> {
    c.execute(
        "INSERT INTO approval_decisions(approval_id, decided_by, decision, reason, created_at) VALUES (?1,?2,?3,?4,?5)",
        params![a.id.as_str(), by, decision, reason, now_ms()],
    )
    .await
    .map_err(|e| if e.to_string().contains("UNIQUE") { AppError::Conflict("you already decided this request".into()) } else { e.into() })?;
    Ok(())
}

async fn approve(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(d): Json<Decision>,
) -> R {
    let p = authenticate(&s, &h).await?;
    let reason = clean_reason(d.reason.as_deref(), "a reason is required")?;
    let c = db::connect(&s.db).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    // read inside the write lock so two approvers cannot both see "one more needed"
    let a = load(&tx, &id).await?;
    can_decide(&tx, &p, &a).await?;
    pending(&a)?;
    record(&tx, &a, &p.actor, "approve", &reason).await?;
    let mut rows = tx.query("SELECT COUNT(*) FROM approval_decisions WHERE approval_id = ?1 AND decision = 'approve'", params![a.id.as_str()]).await?;
    let approved = rows.next().await?.map_or(Ok(0), |r| r.get::<i64>(0))?;
    drop(rows);
    let target = Target {
        ns: Some(&a.namespace),
        flag: None,
        env: Some(&a.to_env),
    };
    if approved < a.required {
        db::audit(&tx, &p.actor, "approval.approve", target, None, Some(&json!({ "id": a.id, "approved": approved, "required": a.required, "reason": reason }))).await?;
        tx.commit().await?;
        return Ok(Json(
            json!({ "status": "pending", "approved": approved, "required": a.required }),
        ));
    }
    let mut saved = vec![];
    for e in &a.payload {
        let before = db::get_config(&tx, &a.namespace, &e.flag, &a.to_env)
            .await?
            .map(|(_, cfg)| cfg);
        let v = db::save_config(
            &tx,
            &a.namespace,
            &e.flag,
            &a.to_env,
            &e.config,
            Some(e.expected_version),
            &p.actor,
        )
        .await
        .map_err(|err| match err {
            AppError::Conflict(m) => AppError::Conflict(format!(
                "{m} ('{}' changed since the request; request the promotion again)",
                e.flag
            )),
            other => other,
        })?;
        db::touch_flag(&tx, &a.namespace, &e.flag, p.owner_id.as_deref()).await?;
        saved.push((&e.flag, v, &e.config));
        let t = Target {
            ns: Some(&a.namespace),
            flag: Some(&e.flag),
            env: Some(&a.to_env),
        };
        let action = if a.is_rollback() {
            format!("config.rollback:approval {}", a.id)
        } else {
            format!("config.promote:{}:approval {}", a.from_env, a.id)
        };
        db::audit(
            &tx,
            &p.actor,
            &action,
            t,
            Some(&json!(before)),
            Some(&json!(e.config)),
        )
        .await?;
    }
    finish(&tx, &a, "approved", &p.actor, Some(&reason)).await?;
    db::audit(&tx, &p.actor, "approval.approve", target, None, Some(&json!({ "id": a.id, "approved": approved, "required": a.required, "reason": reason, "applied": true }))).await?;
    tx.commit().await?;
    for (flag, (v, rev), cfg) in saved {
        s.cache
            .put_config(&a.namespace, flag, &a.to_env, v, rev, cfg)
            .await;
    }
    notice::send(
        &s,
        &c,
        if a.is_rollback() {
            Notice::RollbackApproved(notice_of(&a, &p.actor, &reason, ""))
        } else {
            Notice::ApprovalApproved(notice_of(&a, &p.actor, &reason, ""))
        },
    )
    .await;
    Ok(Json(
        json!({ "status": "approved", "approved": approved, "required": a.required, "applied": a.payload.iter().map(|e| e.flag.as_str()).collect::<Vec<_>>() }),
    ))
}

async fn reject(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(d): Json<Decision>,
) -> R {
    let p = authenticate(&s, &h).await?;
    let reason = clean_reason(d.reason.as_deref(), "a reason is required")?;
    let c = db::connect(&s.db).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    let a = load(&tx, &id).await?;
    can_decide(&tx, &p, &a).await?;
    pending(&a)?;
    record(&tx, &a, &p.actor, "reject", &reason).await?;
    finish(&tx, &a, "rejected", &p.actor, Some(&reason)).await?;
    db::audit(
        &tx,
        &p.actor,
        "approval.reject",
        Target {
            ns: Some(&a.namespace),
            flag: None,
            env: Some(&a.to_env),
        },
        None,
        Some(&json!({ "id": a.id, "reason": reason })),
    )
    .await?;
    tx.commit().await?;
    notice::send(
        &s,
        &c,
        if a.is_rollback() {
            Notice::RollbackClosed(notice_of(&a, &p.actor, &reason, "rejected"))
        } else {
            Notice::ApprovalClosed(notice_of(&a, &p.actor, &reason, "rejected"))
        },
    )
    .await;
    Ok(Json(json!({ "status": "rejected" })))
}

/// The requester (or an admin) withdraws a pending request.
async fn cancel(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(d): Json<Decision>,
) -> R {
    let p = authenticate(&s, &h).await?;
    let reason = clean_reason(d.reason.as_deref(), "a reason is required")?;
    let c = db::connect(&s.db).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    let a = load(&tx, &id).await?;
    if !(p.admin || (p.owner_id.is_some() && p.owner_id == a.requested_by_user)) {
        return Err(AppError::Forbidden);
    }
    pending(&a)?;
    record(&tx, &a, &p.actor, "cancel", &reason).await?;
    finish(&tx, &a, "cancelled", &p.actor, Some(&reason)).await?;
    db::audit(
        &tx,
        &p.actor,
        "approval.cancel",
        Target {
            ns: Some(&a.namespace),
            flag: None,
            env: Some(&a.to_env),
        },
        None,
        Some(&json!({ "id": a.id, "reason": reason })),
    )
    .await?;
    tx.commit().await?;
    notice::send(
        &s,
        &c,
        if a.is_rollback() {
            Notice::RollbackClosed(notice_of(&a, &p.actor, &reason, "cancelled"))
        } else {
            Notice::ApprovalClosed(notice_of(&a, &p.actor, &reason, "cancelled"))
        },
    )
    .await;
    Ok(Json(json!({ "status": "cancelled" })))
}
