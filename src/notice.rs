//! Email notifications: which lifecycle events send mail, who receives each one, and the admin settings that
//! switch events on or off and add CC addresses. Rendering lives in `mail::templates`, delivery in `mail`.
//! Sending never fails the request that caused it.
#![cfg_attr(not(feature = "email"), allow(dead_code))]

use crate::{
    AppState,
    api::R,
    auth::{self, Principal, UserRow, authenticate},
    db::{self, Target},
    error::AppError,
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

/// Settings row holding the global CC list.
const GLOBAL: &str = "*";
const MAX_CC: usize = 20;

pub struct EventInfo {
    pub key: &'static str,
    pub label: &'static str,
    /// Who receives it, shown in the admin UI.
    pub who: &'static str,
    pub default_on: bool,
    /// False for password-related emails: they never go to CC lists, global or per event.
    pub cc_allowed: bool,
}

pub const EVENTS: &[EventInfo] = &[
    EventInfo {
        key: "user_invite",
        label: "New user invitation",
        who: "The new user. Contains the temporary password.",
        default_on: true,
        cc_allowed: false,
    },
    EventInfo {
        key: "user_added",
        label: "User added",
        who: "The user who added them and super admins",
        default_on: true,
        cc_allowed: true,
    },
    EventInfo {
        key: "password_reset",
        label: "Password reset",
        who: "The user. Contains the new password.",
        default_on: true,
        cc_allowed: false,
    },
    EventInfo {
        key: "password_changed",
        label: "Password changed",
        who: "The user",
        default_on: false,
        cc_allowed: false,
    },
    EventInfo {
        key: "passkey_added",
        label: "Passkey added",
        who: "The user",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "passkey_removed",
        label: "Passkey removed",
        who: "The user",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "passkey_only",
        label: "Switched to passkey-only login",
        who: "The user",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "flag_toggled",
        label: "Flag enabled or disabled",
        who: "Flag creator and updater",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "flag_config_updated",
        label: "Flag configuration updated",
        who: "Flag creator and updater",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "flag_deleted",
        label: "Flag deleted",
        who: "Flag creator and updater",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "resource_saved",
        label: "Namespace, environment, tag or flag created or updated",
        who: "Creator and updater",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "rollback_applied",
        label: "Environment rolled back to an earlier version",
        who: "Flag creator and the user who rolled back",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "rollback_requested",
        label: "Rollback needs approval",
        who: "Approvers. CC: requester and flag creators",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "rollback_approved",
        label: "Rollback approved and applied",
        who: "Requester, flag creators and approvers",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "rollback_closed",
        label: "Rollback rejected or cancelled",
        who: "Requester, flag creators and approvers",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "approval_requested",
        label: "Promotion needs approval",
        who: "Approvers. CC: requester and flag creators",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "approval_approved",
        label: "Promotion approved and applied",
        who: "Requester, flag creators and approvers",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "approval_closed",
        label: "Promotion rejected or cancelled",
        who: "Requester, flag creators and approvers",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "api_key_changed",
        label: "API key created or revoked",
        who: "The user who owns the key",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "user_access_changed",
        label: "Approve access granted or revoked",
        who: "The user",
        default_on: false,
        cc_allowed: true,
    },
    EventInfo {
        key: "user_deleted",
        label: "User deleted",
        who: "The deleted user",
        default_on: false,
        cc_allowed: true,
    },
];

pub fn info(key: &str) -> Option<&'static EventInfo> {
    EVENTS.iter().find(|e| e.key == key)
}

/// A user-level change to notify about. Data only; `mail::templates` renders it.
pub struct Invite {
    pub inviter: UserRow,
    pub user: UserRow,
    pub password: String,
}
pub struct Added {
    pub inviter: UserRow,
    pub user: UserRow,
}
pub struct Reset {
    pub user: UserRow,
    pub password: String,
}
pub struct Account {
    pub user: UserRow,
}
pub struct PasskeyChange {
    pub user: UserRow,
    pub name: String,
}
/// Flag change or deletion. `enabled` is set only for an enable/disable toggle.
pub struct FlagChange {
    pub ns: String,
    pub key: String,
    pub env: Option<String>,
    pub enabled: Option<bool>,
    /// Display name of the actor, e.g. `user:alice` or `key:ci`.
    pub by: String,
    /// users.id of the human behind the actor.
    pub by_id: Option<String>,
    pub created_by: Option<String>,
}
pub struct Resource {
    pub kind: &'static str,
    pub name: String,
    pub scope: Option<String>,
    pub created: bool,
    pub by: String,
    pub by_id: Option<String>,
    pub created_by: Option<String>,
}
pub struct Approval {
    pub id: String,
    pub ns: String,
    pub from: String,
    pub to: String,
    pub flags: Vec<String>,
    pub reason: String,
    /// Who did this step: the requester, the approver, or whoever cancelled or rejected.
    pub by: String,
    pub requester_id: Option<String>,
    /// "rejected" or "cancelled" for `ApprovalClosed`, empty otherwise.
    pub outcome: &'static str,
    /// Set when the request is a rollback (`from == to`): the version to restore.
    pub rollback_to: Option<i64>,
}

/// A rollback that was applied directly.
pub struct Rollback {
    pub ns: String,
    pub key: String,
    pub env: String,
    /// The version restored, and the new version it was saved as.
    pub restored: i64,
    pub version: i64,
    pub reason: String,
    pub by: String,
    pub by_id: Option<String>,
    pub created_by: Option<String>,
}

impl Approval {
    pub fn flags_text(&self) -> String {
        self.flags.join(", ")
    }
    /// The version a rollback restores, for the rollback templates.
    pub fn rollback_label(&self) -> String {
        self.rollback_to.map_or("?".into(), |v| v.to_string())
    }
}

impl FlagChange {
    /// "ns/key", with " in env" when the change is for one environment.
    pub fn target(&self) -> String {
        match &self.env {
            Some(e) => format!("{}/{} in {e}", self.ns, self.key),
            None => format!("{}/{}", self.ns, self.key),
        }
    }
    pub fn state(&self) -> &'static str {
        match self.enabled {
            Some(true) => "enabled",
            Some(false) => "disabled",
            None => "updated",
        }
    }
}

impl Resource {
    pub fn verb(&self) -> &'static str {
        if self.created { "created" } else { "updated" }
    }
    pub fn label(&self) -> String {
        match &self.scope {
            Some(s) => format!("{} {s}/{}", self.kind, self.name),
            None => format!("{} {}", self.kind, self.name),
        }
    }
}

impl Access {
    pub fn verb(&self) -> &'static str {
        if self.granted { "granted" } else { "revoked" }
    }
}
pub struct ApiKey {
    pub name: String,
    pub action: &'static str,
    pub by: String,
    pub owner_id: Option<String>,
}
pub struct Access {
    pub user: UserRow,
    pub granted: bool,
}
pub struct Deleted {
    pub username: String,
    pub name: Option<String>,
    pub email: Option<String>,
}

pub enum Notice {
    UserInvited(Invite),
    UserAdded(Added),
    PasswordReset(Reset),
    PasswordChanged(Account),
    PasskeyAdded(PasskeyChange),
    PasskeyRemoved(PasskeyChange),
    PasskeyOnly(Account),
    FlagToggled(FlagChange),
    FlagConfigUpdated(FlagChange),
    FlagDeleted(FlagChange),
    ResourceSaved(Resource),
    RollbackApplied(Rollback),
    RollbackRequested(Approval),
    RollbackApproved(Approval),
    RollbackClosed(Approval),
    ApprovalRequested(Approval),
    ApprovalApproved(Approval),
    ApprovalClosed(Approval),
    ApiKeyChanged(ApiKey),
    UserAccessChanged(Access),
    UserDeleted(Deleted),
}

/// Recipients as identifiers: users.id, usernames, or raw email addresses (contain '@').
#[derive(Default)]
pub struct Audience {
    pub to: Vec<String>,
    pub cc: Vec<String>,
}

impl Notice {
    pub fn key(&self) -> &'static str {
        match self {
            Notice::UserInvited(_) => "user_invite",
            Notice::UserAdded(_) => "user_added",
            Notice::PasswordReset(_) => "password_reset",
            Notice::PasswordChanged(_) => "password_changed",
            Notice::PasskeyAdded(_) => "passkey_added",
            Notice::PasskeyRemoved(_) => "passkey_removed",
            Notice::PasskeyOnly(_) => "passkey_only",
            Notice::FlagToggled(_) => "flag_toggled",
            Notice::FlagConfigUpdated(_) => "flag_config_updated",
            Notice::FlagDeleted(_) => "flag_deleted",
            Notice::ResourceSaved(_) => "resource_saved",
            Notice::RollbackApplied(_) => "rollback_applied",
            Notice::RollbackRequested(_) => "rollback_requested",
            Notice::RollbackApproved(_) => "rollback_approved",
            Notice::RollbackClosed(_) => "rollback_closed",
            Notice::ApprovalRequested(_) => "approval_requested",
            Notice::ApprovalApproved(_) => "approval_approved",
            Notice::ApprovalClosed(_) => "approval_closed",
            Notice::ApiKeyChanged(_) => "api_key_changed",
            Notice::UserAccessChanged(_) => "user_access_changed",
            Notice::UserDeleted(_) => "user_deleted",
        }
    }

    /// Recipients for this event. CC rules are applied by the caller.
    pub async fn audience(&self, c: &Connection) -> Result<Audience, AppError> {
        let some = |v: &Option<String>| v.iter().cloned().collect::<Vec<_>>();
        Ok(match self {
            Notice::UserInvited(x) => Audience {
                to: vec![x.user.id.clone()],
                cc: vec![],
            },
            Notice::UserAdded(x) => Audience {
                to: [vec![x.inviter.id.clone()], super_admins(c).await?].concat(),
                cc: vec![],
            },
            Notice::PasswordReset(x) => Audience {
                to: vec![x.user.id.clone()],
                cc: vec![],
            },
            Notice::PasswordChanged(x) | Notice::PasskeyOnly(x) => Audience {
                to: vec![x.user.id.clone()],
                cc: vec![],
            },
            Notice::PasskeyAdded(x) | Notice::PasskeyRemoved(x) => Audience {
                to: vec![x.user.id.clone()],
                cc: vec![],
            },
            Notice::UserAccessChanged(x) => Audience {
                to: vec![x.user.id.clone()],
                cc: vec![],
            },
            Notice::UserDeleted(x) => Audience {
                to: x.email.iter().cloned().collect(),
                cc: vec![],
            },
            Notice::FlagToggled(x) | Notice::FlagConfigUpdated(x) | Notice::FlagDeleted(x) => {
                Audience {
                    to: [some(&x.created_by), some(&x.by_id)].concat(),
                    cc: vec![],
                }
            }
            Notice::ResourceSaved(x) => Audience {
                to: [some(&x.created_by), some(&x.by_id)].concat(),
                cc: vec![],
            },
            Notice::ApiKeyChanged(x) => Audience {
                to: some(&x.owner_id),
                cc: vec![],
            },
            Notice::RollbackApplied(x) => Audience {
                to: [some(&x.created_by), some(&x.by_id)].concat(),
                cc: vec![],
            },
            Notice::ApprovalRequested(a) | Notice::RollbackRequested(a) => {
                let mut cc = some(&a.requester_id);
                cc.extend(flag_creators(c, &a.ns, &a.flags).await?);
                Audience {
                    to: db::env_approvers(c, &a.to).await?,
                    cc,
                }
            }
            Notice::ApprovalApproved(a)
            | Notice::ApprovalClosed(a)
            | Notice::RollbackApproved(a)
            | Notice::RollbackClosed(a) => {
                let mut to = some(&a.requester_id);
                to.extend(flag_creators(c, &a.ns, &a.flags).await?);
                to.extend(db::env_approvers(c, &a.to).await?);
                Audience { to, cc: vec![] }
            }
        })
    }
}

async fn super_admins(c: &Connection) -> Result<Vec<String>, AppError> {
    let mut rows = c
        .query("SELECT username FROM users WHERE role = 'super_admin'", ())
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(db::s(&r, 0)?);
    }
    Ok(out)
}

/// users.id of whoever created each flag. Flags created before this change have none.
async fn flag_creators(
    c: &Connection,
    ns: &str,
    flags: &[String],
) -> Result<Vec<String>, AppError> {
    let mut out = vec![];
    for f in flags {
        let mut rows = c
            .query(
                "SELECT created_by FROM flags WHERE namespace = ?1 AND flag_key = ?2",
                params![ns, f.as_str()],
            )
            .await?;
        if let Some(r) = rows.next().await? {
            out.extend(db::opt(&r, 0));
        }
    }
    Ok(out)
}

/// Stored state of one event: effective `enabled` (default applied) and its own CC list.
pub struct Setting {
    pub enabled: bool,
    pub cc: Vec<String>,
}

async fn read_row(c: &Connection, event: &str) -> Result<Option<(bool, Vec<String>)>, AppError> {
    let mut rows = c
        .query(
            "SELECT enabled, cc FROM email_settings WHERE event = ?1",
            params![event],
        )
        .await?;
    Ok(match rows.next().await? {
        Some(r) => Some((r.get::<i64>(0)? != 0, serde_json::from_str(&db::s(&r, 1)?)?)),
        None => None,
    })
}

pub async fn setting(c: &Connection, event: &str) -> Result<Setting, AppError> {
    let default_on = info(event).is_some_and(|i| i.default_on);
    Ok(match read_row(c, event).await? {
        Some((enabled, cc)) => Setting { enabled, cc },
        None => Setting {
            enabled: default_on,
            cc: vec![],
        },
    })
}

pub async fn global_cc(c: &Connection) -> Result<Vec<String>, AppError> {
    Ok(read_row(c, GLOBAL)
        .await?
        .map(|(_, cc)| cc)
        .unwrap_or_default())
}

/// Called after a change has committed. Does nothing when email is off. Never fails the caller.
#[cfg(feature = "email")]
pub async fn send(s: &AppState, c: &Connection, n: Notice) {
    if let Some(m) = &s.mail {
        m.dispatch(c, n).await;
    }
}

#[cfg(not(feature = "email"))]
pub async fn send(_: &AppState, _: &Connection, _: Notice) {}

/// True when a password-reset email can go out now: email is running and the event is on.
#[cfg(feature = "email")]
pub async fn can_deliver(s: &AppState, c: &Connection) -> Result<bool, AppError> {
    Ok(s.mail.is_some() && setting(c, "password_reset").await?.enabled)
}

#[cfg(not(feature = "email"))]
pub async fn can_deliver(_: &AppState, _: &Connection) -> Result<bool, AppError> {
    Ok(false)
}

// ---------- admin settings ----------

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/system/email", get(list))
        .route("/v1/system/email/events/:key", put(set_event))
        .route("/v1/system/email/cc", put(set_global_cc))
}

fn admin(p: &Principal) -> Result<(), AppError> {
    p.require_admin()
}

/// Normalised, de-duplicated CC addresses. Rejects anything that does not look like an email.
fn clean_cc(list: &[String]) -> Result<Vec<String>, AppError> {
    if list.len() > MAX_CC {
        return Err(AppError::BadRequest(format!(
            "at most {MAX_CC} CC addresses"
        )));
    }
    let mut out: Vec<String> = vec![];
    for raw in list {
        let e = auth::normalize_email(raw)
            .ok_or_else(|| AppError::BadRequest(format!("'{raw}' is not a valid email address")))?;
        if !out.contains(&e) {
            out.push(e);
        }
    }
    Ok(out)
}

async fn list(State(s): State<AppState>, h: HeaderMap) -> R {
    let p = authenticate(&s, &h).await?;
    admin(&p)?;
    let c = db::connect(&s.db).await?;
    let mut events = vec![];
    for e in EVENTS {
        let st = setting(&c, e.key).await?;
        events.push(json!({ "key": e.key, "label": e.label, "who": e.who, "default_on": e.default_on, "cc_allowed": e.cc_allowed, "enabled": st.enabled, "cc": st.cc }));
    }
    Ok(Json(
        json!({ "events": events, "global_cc": global_cc(&c).await?, "email_enabled": cfg!(feature = "email") }),
    ))
}

#[derive(Deserialize)]
struct EventPatch {
    enabled: Option<bool>,
    cc: Option<Vec<String>>,
}

async fn set_event(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(key): Path<String>,
    Json(b): Json<EventPatch>,
) -> R {
    let p = authenticate(&s, &h).await?;
    admin(&p)?;
    let info = info(&key).ok_or_else(|| AppError::NotFound("unknown email event".into()))?;
    if b.cc.is_some() && !info.cc_allowed {
        return Err(AppError::BadRequest(
            "password-related emails are never copied to CC lists".into(),
        ));
    }
    let c = db::connect(&s.db).await?;
    let before = setting(&c, &key).await?;
    let enabled = b.enabled.unwrap_or(before.enabled);
    let cc = match &b.cc {
        Some(l) => clean_cc(l)?,
        None => before.cc.clone(),
    };
    write_row(&c, &key, enabled, &cc, &p.actor).await?;
    db::audit(
        &c,
        &p.actor,
        "email.settings.update",
        Target::default(),
        Some(&json!({ "event": key, "enabled": before.enabled, "cc": before.cc })),
        Some(&json!({ "event": key, "enabled": enabled, "cc": cc })),
    )
    .await?;
    Ok(Json(json!({ "key": key, "enabled": enabled, "cc": cc })))
}

async fn set_global_cc(State(s): State<AppState>, h: HeaderMap, Json(b): Json<Value>) -> R {
    let p = authenticate(&s, &h).await?;
    admin(&p)?;
    let list: Vec<String> = serde_json::from_value(b.get("cc").cloned().unwrap_or(Value::Null))
        .map_err(|_| AppError::BadRequest("cc must be a list of email addresses".into()))?;
    let cc = clean_cc(&list)?;
    let c = db::connect(&s.db).await?;
    let before = global_cc(&c).await?;
    write_row(&c, GLOBAL, true, &cc, &p.actor).await?;
    db::audit(
        &c,
        &p.actor,
        "email.cc.update",
        Target::default(),
        Some(&json!(before)),
        Some(&json!(cc)),
    )
    .await?;
    Ok(Json(json!({ "global_cc": cc })))
}

async fn write_row(
    c: &Connection,
    event: &str,
    enabled: bool,
    cc: &[String],
    by: &str,
) -> Result<(), AppError> {
    c.execute(
        "INSERT INTO email_settings(event, enabled, cc, updated_at, updated_by) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(event) DO UPDATE SET enabled = excluded.enabled, cc = excluded.cc, updated_at = excluded.updated_at, updated_by = excluded.updated_by",
        params![event, enabled as i64, serde_json::to_string(cc)?, chrono::Utc::now().to_rfc3339(), by],
    )
    .await?;
    Ok(())
}
