//! Login (password), sessions, own-account endpoints, and user management.

use crate::{
    AppState,
    api::{R, bad},
    auth::*,
    db::{self, Target},
    error::AppError,
    model::valid_name,
    notice::{self, Access, Account, Added, Deleted, Invite, Notice, Reset},
};
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::HeaderMap,
    routing::{delete, get, patch, post},
};
use libsql::{Connection, TransactionBehavior, Value, params};
use serde::Deserialize;
use serde_json::json;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/auth/login", post(login))
        .route("/v1/auth/logout", post(logout))
        .route("/v1/auth/forgot-password", post(forgot_password))
        .route("/v1/me", get(me))
        .route("/v1/me/profile", patch(update_profile))
        .route(
            "/v1/me/password",
            post(change_password).delete(remove_password),
        )
        .route("/v1/users", post(create_user).get(list_users))
        .route(
            "/v1/users/:username",
            delete(delete_user).patch(update_user),
        )
}

// A valid hash to verify against when the username is unknown, so both paths cost the same.
const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$hb8w8jx/dbNcyKGGWHE30w$2Xwd5Xctv96sTrI3Q+u489Zecm+8EZpxTflBLbWFNAs";

fn join_err(e: tokio::task::JoinError) -> AppError {
    AppError::Internal(e.to_string())
}

pub async fn hash_pw(pw: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(pw.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| AppError::Internal(e.to_string()))
    })
    .await
    .map_err(join_err)?
}

async fn verify_pw(hash: String, pw: String) -> bool {
    tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash)
            .is_ok_and(|h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok())
    })
    .await
    .unwrap_or(false)
}

fn check_pw(pw: &str) -> Result<(), AppError> {
    if pw.chars().count() < 8 || pw.len() > 256 {
        return Err(bad("password must be 8-256 characters"));
    }
    Ok(())
}

pub fn check_list(what: &str, v: &[String]) -> Result<(), AppError> {
    if v.iter().all(|x| x == "*" || valid_name(x)) {
        Ok(())
    } else {
        Err(bad(&format!("{what}: names must be a-z 0-9 - _ . or *")))
    }
}

/// Starts a session for `user_id` and shapes the login response. Shared with passkey login.
pub async fn session_response(s: &AppState, c: &Connection, user_id: &str) -> R {
    let u = find_user(c, "id", user_id)
        .await?
        .ok_or(AppError::InvalidCredentials)?;
    let (token, expires_at) = create_session(s, c, &u.id).await?;
    Ok(Json(
        json!({ "token": token, "expires_at": expires_at, "must_change_password": u.must_change_password, "user": u.to_json() }),
    ))
}

async fn passkey_count(c: &Connection, user_id: &str) -> Result<i64, AppError> {
    let mut rows = c
        .query(
            "SELECT COUNT(*) FROM passkeys WHERE user_id = ?1",
            params![user_id],
        )
        .await?;
    Ok(rows
        .next()
        .await?
        .map(|r| r.get::<i64>(0))
        .transpose()?
        .unwrap_or(0))
}

/// Turns a UNIQUE violation into a 409 with `msg`; every other database error stays a 500.
fn unique_violation(msg: &'static str) -> impl Fn(libsql::Error) -> AppError {
    move |e| {
        if e.to_string().contains("UNIQUE") {
            AppError::Conflict(msg.into())
        } else {
            e.into()
        }
    }
}

/// Nullable text for a bound parameter: NULL never matches in a UNIQUE check, so "no email" can't collide.
fn text_or_null(v: &Option<String>) -> Value {
    v.clone().map_or(Value::Null, Value::Text)
}

// ---------- login / session ----------

#[derive(Deserialize)]
struct Login {
    /// Username or email. Old clients sent "username", which still works.
    #[serde(alias = "username")]
    identifier: String,
    password: String,
}

async fn login(State(s): State<AppState>, Json(b): Json<Login>) -> R {
    let c = db::connect(&s.db).await?;
    let ident = b.identifier.trim().to_lowercase();
    let mut rows = c
        .query(
            "SELECT id, password_hash FROM users WHERE username = ?1 OR email = ?1",
            params![ident.as_str()],
        )
        .await?;
    let (id, hash) = match rows.next().await? {
        Some(r) => (Some(db::s(&r, 0)?), db::opt(&r, 1)), // hash NULL = passkey-only user
        None => (None, None),
    };
    let verified = verify_pw(
        hash.clone().unwrap_or_else(|| DUMMY_HASH.into()),
        b.password,
    )
    .await;
    match (id, hash, verified) {
        (Some(id), Some(_), true) => session_response(&s, &c, &id).await,
        _ => Err(AppError::InvalidCredentials),
    }
}

async fn logout(State(s): State<AppState>, h: HeaderMap) -> R {
    authenticate_any(&s, &h).await?;
    if let Some(t) = bearer(&h).filter(|t| t.starts_with("abs_")) {
        let c = db::connect(&s.db).await?;
        c.execute(
            "DELETE FROM sessions WHERE token_hash = ?1",
            params![sha_hex(t)],
        )
        .await?;
    }
    Ok(Json(json!({ "ok": true })))
}

async fn me(State(s): State<AppState>, h: HeaderMap) -> R {
    let p = authenticate_any(&s, &h).await?;
    let u = p.user()?;
    let c = db::connect(&s.db).await?;
    let mut v = u.to_json();
    v["passkeys"] = json!(passkey_count(&c, &u.id).await?);
    Ok(Json(v))
}

// ---------- own profile ----------

#[derive(Deserialize)]
struct Profile {
    /// Both fields are replaced; an empty string clears it.
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
}

fn clean_name(n: &str) -> Result<Option<String>, AppError> {
    let n = n.trim();
    if n.chars().count() > 100 {
        return Err(bad("name must be at most 100 characters"));
    }
    Ok((!n.is_empty()).then(|| n.to_string()))
}

fn clean_email(e: &str) -> Result<Option<String>, AppError> {
    if e.trim().is_empty() {
        return Ok(None);
    }
    normalize_email(e)
        .map(Some)
        .ok_or_else(|| bad("email doesn't look valid"))
}

async fn update_profile(State(s): State<AppState>, h: HeaderMap, Json(b): Json<Profile>) -> R {
    let p = authenticate_any(&s, &h).await?;
    let u = p.user()?;
    let name = clean_name(&b.name)?;
    let email = clean_email(&b.email)?;
    let c = db::connect(&s.db).await?;
    if email.is_some() {
        let mut rows = c
            .query(
                "SELECT 1 FROM users WHERE email = ?1 AND id <> ?2",
                params![text_or_null(&email), u.id.as_str()],
            )
            .await?;
        if rows.next().await?.is_some() {
            return Err(AppError::Conflict("that email is already in use".into()));
        }
    }
    c.execute(
        "UPDATE users SET name = ?1, email = ?2 WHERE id = ?3",
        params![text_or_null(&name), text_or_null(&email), u.id.as_str()],
    )
    .await
    .map_err(unique_violation("that email is already in use"))?;
    db::audit(
        &c,
        &p.actor,
        "user.profile_update",
        Target::default(),
        None,
        Some(&json!({ "name": name, "email": email })),
    )
    .await?;
    let fresh = find_user(&c, "id", &u.id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    Ok(Json(fresh.to_json()))
}

// ---------- own password ----------

#[derive(Deserialize)]
struct ChangePw {
    /// Required if the account currently has a password.
    current_password: Option<String>,
    new_password: String,
}

async fn change_password(State(s): State<AppState>, h: HeaderMap, Json(b): Json<ChangePw>) -> R {
    let p = authenticate_any(&s, &h).await?;
    let u = p.user()?;
    check_pw(&b.new_password)?;
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            "SELECT password_hash FROM users WHERE id = ?1",
            params![u.id.as_str()],
        )
        .await?;
    let current = rows.next().await?.and_then(|r| db::opt(&r, 0));
    if let Some(hash) = current {
        let cur = b
            .current_password
            .ok_or_else(|| bad("current_password is required"))?;
        if cur == b.new_password {
            return Err(bad("new password must differ from the current one"));
        }
        if !verify_pw(hash, cur).await {
            return Err(AppError::InvalidCredentials);
        }
    }
    let new_hash = hash_pw(b.new_password).await?;
    c.execute(
        "UPDATE users SET password_hash = ?1, must_change_password = 0 WHERE id = ?2",
        params![new_hash, u.id.as_str()],
    )
    .await?;
    // every other session of this user is dropped
    let keep = bearer(&h).map(sha_hex).unwrap_or_default();
    c.execute(
        "DELETE FROM sessions WHERE user_id = ?1 AND token_hash <> ?2",
        params![u.id.as_str(), keep],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "user.password_change",
        Target::default(),
        None,
        None,
    )
    .await?;
    notice::send(&s, &c, Notice::PasswordChanged(Account { user: u.clone() })).await;
    Ok(Json(json!({ "ok": true })))
}

/// Switch to passkey-only login. Needs at least one registered passkey so the account can't lock itself out.
async fn remove_password(State(s): State<AppState>, h: HeaderMap) -> R {
    let p = authenticate_any(&s, &h).await?;
    let u = p.user()?;
    let c = db::connect(&s.db).await?;
    if passkey_count(&c, &u.id).await? == 0 {
        return Err(bad("register a passkey before removing the password"));
    }
    c.execute(
        "UPDATE users SET password_hash = NULL, must_change_password = 0 WHERE id = ?1",
        params![u.id.as_str()],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "user.password_remove",
        Target::default(),
        None,
        None,
    )
    .await?;
    notice::send(&s, &c, Notice::PasskeyOnly(Account { user: u.clone() })).await;
    Ok(Json(json!({ "ok": true })))
}

// ---------- user management ----------

fn default_role() -> String {
    "user".into()
}

#[derive(Deserialize)]
struct NewUser {
    username: String,
    #[serde(default)]
    name: String,
    /// Unique across users when given.
    #[serde(default)]
    email: String,
    /// Temporary: the user must change it on first login.
    password: String,
    /// "user" (default) or "admin". There is exactly one super admin and it is never created here.
    #[serde(default = "default_role")]
    role: String,
    // The fields below only apply to role "user"; admins hold everything.
    #[serde(default)]
    namespaces: Vec<String>,
    #[serde(default)]
    environments: Vec<String>,
    /// Where `write` applies; omitted = same as `namespaces` / `environments`.
    edit_namespaces: Option<Vec<String>>,
    edit_environments: Option<Vec<String>>,
    #[serde(default)]
    write: bool,
    #[serde(default)]
    approval_envs: Vec<String>,
    #[serde(default)]
    add_users: bool,
    #[serde(default)]
    delete_users: bool,
    #[serde(default)]
    approve: bool,
    #[serde(default)]
    version_envs: Vec<String>,
}

async fn create_user(State(s): State<AppState>, h: HeaderMap, Json(b): Json<NewUser>) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    if !(p.admin || p.perms.add_users) {
        return Err(AppError::Denied("you may not add users".into()));
    }
    if !valid_name(&b.username) {
        return Err(bad("username must be 1-64 chars of a-z 0-9 - _ ."));
    }
    check_pw(&b.password)?;
    let temp_password = b.password.clone();
    let name = clean_name(&b.name)?;
    let email = clean_email(&b.email)?;
    if b.role != "user" && b.role != "admin" {
        return Err(bad("role must be 'user' or 'admin'"));
    }
    let edit_namespaces = b
        .edit_namespaces
        .clone()
        .unwrap_or_else(|| b.namespaces.clone());
    let edit_environments = b
        .edit_environments
        .clone()
        .unwrap_or_else(|| b.environments.clone());
    for (what, l) in [
        ("namespaces", &b.namespaces),
        ("environments", &b.environments),
        ("approval_envs", &b.approval_envs),
        ("version_envs", &b.version_envs),
        ("edit_namespaces", &edit_namespaces),
        ("edit_environments", &edit_environments),
    ] {
        check_list(what, l)?;
    }
    let perms = if b.role == "admin" {
        Perms::full()
    } else {
        Perms {
            namespaces: b.namespaces,
            environments: b.environments,
            edit_namespaces,
            edit_environments,
            write: b.write,
            approval_envs: b.approval_envs,
            add_users: b.add_users,
            delete_users: b.delete_users,
            approve: b.approve,
            version_envs: b.version_envs,
        }
    };
    if rank(&b.role) > me.rank() || !perms.is_subset_of(&p.perms) {
        return Err(AppError::Denied(
            "a user can only be given permissions you hold yourself (and must inherit your approval requirements)".into(),
        ));
    }
    let c = db::connect(&s.db).await?;
    let mut taken = c
        .query(
            "SELECT 1 FROM users WHERE username = ?1 OR email = ?2",
            params![b.username.as_str(), text_or_null(&email)],
        )
        .await?;
    if taken.next().await?.is_some() {
        return Err(AppError::Conflict(
            "that username or email is already in use".into(),
        ));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let hash = hash_pw(b.password).await?;
    c.execute(
        "INSERT INTO users(id, username, password_hash, role, namespaces, environments, access, approval_envs, add_users, delete_users, must_change_password, created_by, created_at, name, email, can_approve, edit_namespaces, edit_environments, version_envs)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,1,?11,?12,?13,?14,?15,?16,?17,?18)",
        params![
            id.as_str(),
            b.username.as_str(),
            hash,
            b.role.as_str(),
            serde_json::to_string(&perms.namespaces)?,
            serde_json::to_string(&perms.environments)?,
            if perms.write { "write" } else { "read" },
            serde_json::to_string(&perms.approval_envs)?,
            perms.add_users as i64,
            perms.delete_users as i64,
            me.id.as_str(),
            now_ms(),
            text_or_null(&name),
            text_or_null(&email),
            perms.approve as i64,
            serde_json::to_string(&perms.edit_namespaces)?,
            serde_json::to_string(&perms.edit_environments)?,
            serde_json::to_string(&perms.version_envs)?
        ],
    )
    .await
    .map_err(unique_violation("that username or email is already in use"))?;
    let user = find_user(&c, "id", &id)
        .await?
        .ok_or_else(|| AppError::Internal("user vanished".into()))?;
    let created = user.to_json();
    db::audit(
        &c,
        &p.actor,
        "user.create",
        Target::default(),
        None,
        Some(&created),
    )
    .await?;
    notice::send(
        &s,
        &c,
        Notice::UserInvited(Invite {
            inviter: me.clone(),
            user: user.clone(),
            password: temp_password,
        }),
    )
    .await;
    notice::send(
        &s,
        &c,
        Notice::UserAdded(Added {
            inviter: me.clone(),
            user,
        }),
    )
    .await;
    Ok(Json(created))
}

#[derive(Deserialize)]
struct Forgot {
    /// Username or email.
    identifier: String,
}

fn random_password() -> String {
    use rand::{Rng, distributions::Alphanumeric};
    rand::thread_rng()
        .sample_iter(Alphanumeric)
        .take(12)
        .map(char::from)
        .collect()
}

/// Replaces the password with a new random one and emails it. Only done when the email can be delivered, so
/// nobody is locked out. Gives the same answer whether or not the account exists.
async fn forgot_password(State(s): State<AppState>, Json(b): Json<Forgot>) -> R {
    const REPLY: &str =
        "If the account exists and has an email address, a new password has been sent.";
    let c = db::connect(&s.db).await?;
    if !notice::can_deliver(&s, &c).await? {
        return Err(bad(
            "password reset by email is not available on this server",
        ));
    }
    let ident = b.identifier.trim().to_lowercase();
    let mut rows = c
        .query(
            "SELECT id FROM users WHERE (username = ?1 OR email = ?1) AND email IS NOT NULL",
            params![ident.as_str()],
        )
        .await?;
    let Some(r) = rows.next().await? else {
        // same work as the real path, so the reply time does not reveal the account
        let _ = hash_pw(random_password()).await;
        return Ok(Json(json!({ "ok": true, "message": REPLY })));
    };
    let id = db::s(&r, 0)?;
    drop(rows);
    let password = random_password();
    let hash = hash_pw(password.clone()).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    tx.execute(
        "UPDATE users SET password_hash = ?1, must_change_password = 1 WHERE id = ?2",
        params![hash, id.as_str()],
    )
    .await?;
    // a reset ends every session of the account
    tx.execute(
        "DELETE FROM sessions WHERE user_id = ?1",
        params![id.as_str()],
    )
    .await?;
    let user = find_user(&tx, "id", &id)
        .await?
        .ok_or_else(|| AppError::Internal("user vanished".into()))?;
    db::audit(
        &tx,
        &format!("user:{}", user.username),
        "user.password_reset",
        Target::default(),
        None,
        None,
    )
    .await?;
    tx.commit().await?;
    notice::send(&s, &c, Notice::PasswordReset(Reset { user, password })).await;
    Ok(Json(json!({ "ok": true, "message": REPLY })))
}

#[derive(Deserialize)]
struct ListQ {
    /// Case-insensitive match on username, name and email.
    q: Option<String>,
    /// user | admin | super_admin
    role: Option<String>,
    /// username (default) | -username | created | -created | last_login | -last_login
    sort: Option<String>,
    page: Option<i64>,
    per_page: Option<i64>,
}

async fn list_users(State(s): State<AppState>, h: HeaderMap, Query(f): Query<ListQ>) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    let role = f.role.unwrap_or_default();
    if !["", "user", "admin", "super_admin"].contains(&role.as_str()) {
        return Err(bad("role must be user, admin or super_admin"));
    }
    let order = match f.sort.as_deref().unwrap_or("username") {
        "username" => "username ASC",
        "-username" => "username DESC",
        "created" => "created_at ASC, username ASC",
        "-created" => "created_at DESC, username ASC",
        "last_login" => "last_login_at IS NULL, last_login_at ASC, username ASC",
        "-last_login" => "last_login_at IS NULL DESC, last_login_at DESC, username ASC",
        _ => {
            return Err(bad(
                "sort must be username, created or last_login, optionally prefixed with -",
            ));
        }
    };
    let pat = crate::paging::like(f.q.as_deref().unwrap_or(""));
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            &format!("SELECT {USER_COLS} FROM users WHERE (?1 = '' OR role = ?1) AND lower(username || ' ' || coalesce(name, '') || ' ' || coalesce(email, '')) LIKE ?2 ESCAPE '\\' ORDER BY {order}"),
            params![role.as_str(), pat.as_str()],
        )
        .await?;
    let manager = p.admin || p.perms.add_users || p.perms.delete_users;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        let u = user_from_row(&r)?;
        if manager || u.id == me.id {
            out.push(u.to_json());
        }
    }
    Ok(Json(match crate::paging::Paging::new(f.page, f.per_page) {
        Some(pg) => pg.slice(out),
        None => json!(out),
    }))
}

async fn delete_user(State(s): State<AppState>, h: HeaderMap, Path(name): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    if !(p.admin || p.perms.delete_users) {
        return Err(AppError::Denied("you may not delete users".into()));
    }
    let c = db::connect(&s.db).await?;
    let target = find_user(&c, "username", &name)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))?;
    if target.id == me.id {
        return Err(bad("you cannot delete yourself"));
    }
    if target.role == "super_admin" {
        return Err(AppError::Denied("the super admin cannot be deleted".into()));
    }
    if target.rank() > me.rank() || !target.perms.is_subset_of(&p.perms) {
        return Err(AppError::Denied(
            "that user holds permissions beyond yours".into(),
        ));
    }
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    let id = target.id.as_str();
    for sql in [
        "DELETE FROM sessions WHERE user_id = ?1",
        "DELETE FROM passkeys WHERE user_id = ?1",
        "DELETE FROM auth_challenges WHERE user_id = ?1",
        // keys minted by the user stop working with them
        "UPDATE api_keys SET revoked = 1 WHERE created_by = ?1",
        "DELETE FROM users WHERE id = ?1",
    ] {
        tx.execute(sql, params![id]).await?;
    }
    db::audit(
        &tx,
        &p.actor,
        "user.delete",
        Target::default(),
        Some(&target.to_json()),
        None,
    )
    .await?;
    tx.commit().await?;
    notice::send(
        &s,
        &c,
        Notice::UserDeleted(Deleted {
            username: target.username.clone(),
            name: target.name.clone(),
            email: target.email.clone(),
        }),
    )
    .await;
    Ok(Json(json!({ "deleted": name })))
}

/// Every field is optional; what is missing stays as it is. Applies from the user's next request on.
#[derive(Deserialize)]
struct UpdateBody {
    namespaces: Option<Vec<String>>,
    environments: Option<Vec<String>>,
    edit_namespaces: Option<Vec<String>>,
    edit_environments: Option<Vec<String>>,
    write: Option<bool>,
    approval_envs: Option<Vec<String>>,
    add_users: Option<bool>,
    delete_users: Option<bool>,
    approve: Option<bool>,
    version_envs: Option<Vec<String>>,
}
/// Changes a user's permissions after the fact. Nothing cascades: sessions and API keys they already made are left
/// alone, and the new permissions are read on each later request. `approve` is the global approve switch and, as it
/// always was, an admin's call (it works on admins too). The other fields only apply to role "user" and follow the
/// rules of creating a user: you may only hand out what you hold yourself, and not edit someone who holds more than you.
async fn update_user(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(name): Path<String>,
    Json(b): Json<UpdateBody>,
) -> R {
    let p = authenticate(&s, &h).await?;
    let me = p.user()?;
    let c = db::connect(&s.db).await?;
    let target = find_user(&c, "username", &name)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))?;
    let perms_given = b.namespaces.is_some()
        || b.environments.is_some()
        || b.edit_namespaces.is_some()
        || b.edit_environments.is_some()
        || b.write.is_some()
        || b.approval_envs.is_some()
        || b.add_users.is_some()
        || b.delete_users.is_some()
        || b.version_envs.is_some();
    if b.approve.is_none() && !perms_given {
        return Err(bad("nothing to change"));
    }
    if b.approve.is_some() {
        p.require_admin()?;
    }
    let mut perms = target.perms.clone();
    if perms_given {
        if !(p.admin || p.perms.add_users) {
            return Err(AppError::Denied(
                "you may not change users' permissions".into(),
            ));
        }
        if target.id == me.id {
            return Err(bad("you cannot change your own permissions"));
        }
        if target.role != "user" {
            return Err(bad(
                "admins hold every permission; only users have permissions to change",
            ));
        }
        if !target.perms.is_subset_of(&p.perms) {
            return Err(AppError::Denied(
                "that user holds permissions beyond yours".into(),
            ));
        }
        for (what, l) in [
            ("namespaces", &b.namespaces),
            ("environments", &b.environments),
            ("edit_namespaces", &b.edit_namespaces),
            ("edit_environments", &b.edit_environments),
            ("approval_envs", &b.approval_envs),
            ("version_envs", &b.version_envs),
        ] {
            if let Some(l) = l {
                check_list(what, l)?;
            }
        }
        // an edit scope that equalled the read scope keeps following it, as it does at creation
        let followed_ns = perms.edit_namespaces == perms.namespaces;
        let followed_env = perms.edit_environments == perms.environments;
        if let Some(v) = b.namespaces.clone() {
            perms.namespaces = v;
            if followed_ns && b.edit_namespaces.is_none() {
                perms.edit_namespaces = perms.namespaces.clone();
            }
        }
        if let Some(v) = b.environments.clone() {
            perms.environments = v;
            if followed_env && b.edit_environments.is_none() {
                perms.edit_environments = perms.environments.clone();
            }
        }
        perms.edit_namespaces = b.edit_namespaces.clone().unwrap_or(perms.edit_namespaces);
        perms.edit_environments = b
            .edit_environments
            .clone()
            .unwrap_or(perms.edit_environments);
        perms.write = b.write.unwrap_or(perms.write);
        perms.approval_envs = b.approval_envs.clone().unwrap_or(perms.approval_envs);
        perms.version_envs = b.version_envs.clone().unwrap_or(perms.version_envs);
        perms.add_users = b.add_users.unwrap_or(perms.add_users);
        perms.delete_users = b.delete_users.unwrap_or(perms.delete_users);
        if !perms.is_subset_of(&p.perms) {
            return Err(AppError::Denied(
                "a user can only be given permissions you hold yourself (and must inherit your approval requirements)".into(),
            ));
        }
    }
    let approve = b.approve.unwrap_or(target.perms.approve);
    if !perms_given {
        c.execute(
            "UPDATE users SET can_approve = ?1 WHERE id = ?2",
            params![approve as i64, target.id.as_str()],
        )
        .await?;
    } else {
        c.execute(
        "UPDATE users SET namespaces = ?1, environments = ?2, access = ?3, approval_envs = ?4, add_users = ?5, delete_users = ?6, can_approve = ?7, edit_namespaces = ?8, edit_environments = ?9, version_envs = ?10 WHERE id = ?11",
        params![
            serde_json::to_string(&perms.namespaces)?,
            serde_json::to_string(&perms.environments)?,
            if perms.write { "write" } else { "read" },
            serde_json::to_string(&perms.approval_envs)?,
            perms.add_users as i64,
            perms.delete_users as i64,
            approve as i64,
            serde_json::to_string(&perms.edit_namespaces)?,
            serde_json::to_string(&perms.edit_environments)?,
            serde_json::to_string(&perms.version_envs)?,
            target.id.as_str()
        ],
    )
    .await?;
    }
    let after = find_user(&c, "id", &target.id)
        .await?
        .ok_or_else(|| AppError::Internal("user vanished".into()))?
        .to_json();
    db::audit(
        &c,
        &p.actor,
        match (perms_given, b.approve) {
            (false, Some(true)) => "user.approve.grant",
            (false, _) => "user.approve.revoke",
            _ => "user.update",
        },
        Target::default(),
        Some(&target.to_json()),
        Some(&after),
    )
    .await?;
    if let Some(granted) = b.approve.filter(|a| *a != target.perms.approve) {
        notice::send(
            &s,
            &c,
            Notice::UserAccessChanged(Access {
                user: target,
                granted,
            }),
        )
        .await;
    }
    Ok(Json(after))
}
