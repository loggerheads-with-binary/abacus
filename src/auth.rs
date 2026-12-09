//! Principals: a logged-in user (session token `abs_…`) or an API key (`abk_…` or hand-inserted).
//! Both reduce to the same `Perms`, so every handler checks permissions one way.

use crate::{AppState, db, error::AppError};
use axum::http::HeaderMap;
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use libsql::{Connection, Row, params};
use rand::RngCore;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::net::IpAddr;

pub fn sha_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

/// One timestamp format everywhere, so string comparison in SQL is also time comparison.
pub fn now_ms() -> String {
    ts(Utc::now())
}

pub fn ts(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn new_token(prefix: &str) -> String {
    let mut b = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut b);
    format!("{prefix}{}", hex::encode(b))
}

pub fn bearer(h: &HeaderMap) -> Option<&str> {
    h.get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .or_else(|| h.get("x-api-key").and_then(|v| v.to_str().ok()))
}

pub fn covers(list: &[String], x: &str) -> bool {
    list.iter().any(|v| v == "*" || v == x)
}

fn list_subset(child: &[String], parent: &[String]) -> bool {
    parent.iter().any(|x| x == "*")
        || (!child.iter().any(|x| x == "*") && child.iter().all(|x| parent.contains(x)))
}

pub fn rank(role: &str) -> u8 {
    match role {
        "super_admin" => 2,
        "admin" => 1,
        _ => 0,
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Perms {
    pub namespaces: Vec<String>,
    pub environments: Vec<String>,
    /// Where `write` applies, within the read scope above. `["*"]` = the whole read scope.
    pub edit_namespaces: Vec<String>,
    pub edit_environments: Vec<String>,
    /// May change flags and configs (otherwise read/evaluate only).
    pub write: bool,
    /// Promotions into these environments need another user's approval; direct edits there are blocked.
    pub approval_envs: Vec<String>,
    pub add_users: bool,
    pub delete_users: bool,
    /// May decide promotions, but only in environments whose approver list names them. Revocable per user.
    pub approve: bool,
    /// Version Management: may roll a config back, only in these environments.
    pub version_envs: Vec<String>,
}

impl Perms {
    pub fn full() -> Self {
        Perms {
            namespaces: vec!["*".into()],
            environments: vec!["*".into()],
            edit_namespaces: vec!["*".into()],
            edit_environments: vec!["*".into()],
            write: true,
            approval_envs: vec![],
            add_users: true,
            delete_users: true,
            approve: true,
            version_envs: vec!["*".into()],
        }
    }

    /// "permissions <= parent": nothing the parent lacks, and no escape from the parent's approval requirements.
    pub fn is_subset_of(&self, p: &Perms) -> bool {
        list_subset(&self.namespaces, &p.namespaces)
            && list_subset(&self.environments, &p.environments)
            && list_subset(&self.edit_namespaces, &p.edit_namespaces)
            && list_subset(&self.edit_environments, &p.edit_environments)
            && (!self.write || p.write)
            && (!self.add_users || p.add_users)
            && (!self.delete_users || p.delete_users)
            && (!self.approve || p.approve)
            && list_subset(&self.version_envs, &p.version_envs)
            // conservative: whoever the parent hands out access to inherits every approval requirement the parent has
            && (self.approval_envs.iter().any(|x| x == "*") || p.approval_envs.iter().all(|e| self.approval_envs.contains(e)))
    }
}

#[derive(Clone, Debug)]
pub struct UserRow {
    pub id: String,
    pub username: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub role: String,
    pub perms: Perms,
    pub must_change_password: bool,
    pub has_password: bool,
    pub created_by: Option<String>,
    pub created_at: String,
    pub last_login_at: Option<String>,
}

impl UserRow {
    /// Full name when set, otherwise the username.
    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.username)
    }
    pub fn rank(&self) -> u8 {
        rank(&self.role)
    }
    pub fn is_admin(&self) -> bool {
        self.rank() > 0
    }
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id, "username": self.username, "name": self.name, "email": self.email,
            "avatar_url": self.email.as_deref().map(gravatar_url),
            "role": self.role, "permissions": self.perms,
            "has_password": self.has_password, "must_change_password": self.must_change_password,
            "created_by": self.created_by, "created_at": self.created_at, "last_login_at": self.last_login_at,
        })
    }
}

/// Gravatar wants the MD5 of the trimmed, lowercased address. `d=mp` is the generic silhouette
/// for addresses without an image, so the page never shows a broken image.
pub fn gravatar_url(email: &str) -> String {
    format!(
        "https://www.gravatar.com/avatar/{:x}?s=160&d=mp",
        md5::compute(email.trim().to_lowercase())
    )
}

/// Returns the normalised (trimmed, lowercased) address, or None if it doesn't look like one.
pub fn normalize_email(raw: &str) -> Option<String> {
    let e = raw.trim().to_lowercase();
    let (local, domain) = e.split_once('@')?;
    let ok = e.len() <= 254
        && !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !e.contains(char::is_whitespace)
        && !domain.contains('@');
    ok.then_some(e)
}

pub const USER_COLS: &str = "id, username, role, namespaces, environments, access, approval_envs, add_users, delete_users, must_change_password, password_hash IS NOT NULL, created_by, created_at, name, email, can_approve, last_login_at, edit_namespaces, edit_environments, version_envs";

pub fn user_from_row(r: &Row) -> Result<UserRow, AppError> {
    let role = db::s(r, 2)?;
    let approve = r.get::<i64>(15)? != 0;
    // admin / super_admin hold every permission regardless of the stored columns, except `approve`, which stays revocable
    let perms = if rank(&role) > 0 {
        Perms {
            approve,
            ..Perms::full()
        }
    } else {
        Perms {
            namespaces: serde_json::from_str(&db::s(r, 3)?)?,
            environments: serde_json::from_str(&db::s(r, 4)?)?,
            edit_namespaces: serde_json::from_str(&db::s(r, 17)?)?,
            edit_environments: serde_json::from_str(&db::s(r, 18)?)?,
            write: db::s(r, 5)? == "write",
            approval_envs: serde_json::from_str(&db::s(r, 6)?)?,
            add_users: r.get::<i64>(7)? != 0,
            delete_users: r.get::<i64>(8)? != 0,
            approve,
            version_envs: serde_json::from_str(&db::s(r, 19)?)?,
        }
    };
    Ok(UserRow {
        id: db::s(r, 0)?,
        username: db::s(r, 1)?,
        name: db::opt(r, 13),
        email: db::opt(r, 14),
        role,
        perms,
        must_change_password: r.get::<i64>(9)? != 0,
        has_password: r.get::<i64>(10)? != 0,
        created_by: db::opt(r, 11),
        created_at: db::s(r, 12)?,
        last_login_at: db::opt(r, 16),
    })
}

pub async fn find_user(
    c: &Connection,
    col: &'static str,
    val: &str,
) -> Result<Option<UserRow>, AppError> {
    let mut rows = c
        .query(
            &format!("SELECT {USER_COLS} FROM users WHERE {col} = ?1"),
            params![val],
        )
        .await?;
    match rows.next().await? {
        Some(r) => Ok(Some(user_from_row(&r)?)),
        None => Ok(None),
    }
}

pub struct Principal {
    /// For audit: `user:alice` or `key:ci`.
    pub actor: String,
    /// `session` for a logged-in user, otherwise the key kind: user, service, client, generator or access.
    pub kind: &'static str,
    /// api_keys.id; None for sessions.
    pub key_id: Option<String>,
    /// Used by /v1/evaluate when the request names no namespace / environment.
    pub default_ns: Option<String>,
    pub default_env: Option<String>,
    /// The flag tags this key may evaluate; None = any flag.
    pub tags: Option<Vec<String>>,
    /// Set for sessions only. API keys cannot manage users, keys or approvals.
    pub user: Option<UserRow>,
    /// The human accountable for this principal: the user, or the user who minted the key.
    pub owner_id: Option<String>,
    pub perms: Perms,
    /// Create namespaces/environments, read the global audit log.
    pub admin: bool,
}

impl Principal {
    pub fn can_read(&self, ns: &str, env: Option<&str>) -> bool {
        covers(&self.perms.namespaces, ns)
            && env.is_none_or(|e| covers(&self.perms.environments, e))
    }
    pub fn can_write(&self, ns: &str, env: Option<&str>) -> bool {
        self.perms.write
            && self.can_read(ns, env)
            && covers(&self.perms.edit_namespaces, ns)
            && env.is_none_or(|e| covers(&self.perms.edit_environments, e))
    }
    /// Version Management in `env` (and the right to see it).
    pub fn can_roll_back(&self, ns: &str, env: &str) -> bool {
        self.can_read(ns, Some(env)) && covers(&self.perms.version_envs, env)
    }
    pub fn needs_approval(&self, env: &str) -> bool {
        covers(&self.perms.approval_envs, env)
    }
    pub fn require_admin(&self) -> Result<(), AppError> {
        if self.admin {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
    /// Only a logged-in user, never an API key.
    pub fn user(&self) -> Result<&UserRow, AppError> {
        self.user.as_ref().ok_or_else(|| {
            AppError::Denied("this action needs a logged-in user, not an API key".into())
        })
    }
}

pub async fn create_session(
    s: &AppState,
    c: &Connection,
    user_id: &str,
) -> Result<(String, String), AppError> {
    let token = new_token("abs_");
    let expires = ts(Utc::now() + Duration::hours(s.session_ttl_hours));
    c.execute(
        "INSERT INTO sessions(token_hash, user_id, created_at, expires_at) VALUES (?1,?2,?3,?4)",
        params![sha_hex(&token), user_id, now_ms(), expires.as_str()],
    )
    .await?;
    c.execute(
        "DELETE FROM sessions WHERE expires_at < ?1",
        params![now_ms()],
    )
    .await?;
    c.execute(
        "UPDATE users SET last_login_at = ?1 WHERE id = ?2",
        params![now_ms(), user_id],
    )
    .await?;
    Ok((token, expires))
}

/// Like `authenticate` but lets a user whose password change is still pending through
/// (used by the few endpoints they need to get out of that state).
pub async fn authenticate_any(s: &AppState, h: &HeaderMap) -> Result<Principal, AppError> {
    let token = bearer(h).ok_or(AppError::Unauthorized)?;
    let c = db::connect(&s.db).await?;
    let hash = sha_hex(token);

    if token.starts_with("abs_") {
        let mut rows = c
            .query(
                "SELECT user_id, expires_at FROM sessions WHERE token_hash = ?1",
                params![hash],
            )
            .await?;
        let r = rows.next().await?.ok_or(AppError::Unauthorized)?;
        let exp = DateTime::parse_from_rfc3339(&db::s(&r, 1)?)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        if exp < Utc::now() {
            return Err(AppError::Unauthorized);
        }
        let u = find_user(&c, "id", &db::s(&r, 0)?)
            .await?
            .ok_or(AppError::Unauthorized)?;
        return Ok(Principal {
            actor: format!("user:{}", u.username),
            kind: "session",
            key_id: None,
            default_ns: None,
            default_env: None,
            tags: None,
            owner_id: Some(u.id.clone()),
            perms: u.perms.clone(),
            admin: u.is_admin(),
            user: Some(u),
        });
    }

    let now = now_ms();
    let mut rows = c
        .query(
            "SELECT k.name, k.role, k.namespaces, k.environments, k.approval_envs, k.created_by, k.edit_namespaces, k.edit_environments,
                    k.kind, k.default_namespace, k.default_environment, k.tags, k.allowed_ips, k.id
             FROM api_keys k LEFT JOIN api_keys g ON g.id = k.parent_id
             WHERE k.key_hash = ?1 AND k.revoked = 0 AND (k.expires_at IS NULL OR k.expires_at > ?2)
               AND (k.parent_id IS NULL OR (g.revoked = 0 AND (g.expires_at IS NULL OR g.expires_at > ?2)))",
            params![hash, now],
        )
        .await?;
    let r = rows.next().await?.ok_or(AppError::Unauthorized)?;
    let allowed_ips: Vec<String> = serde_json::from_str(&db::s(&r, 12)?)?;
    // fail closed: a restricted key with no known caller address is refused
    let ip = h.get(IP_HEADER).and_then(|v| v.to_str().ok());
    if !allowed_ips.is_empty() && !ip.is_some_and(|ip| ip_allowed(&allowed_ips, ip)) {
        return Err(AppError::Denied(
            "this API key cannot be used from your IP address".into(),
        ));
    }
    let role = db::s(&r, 1)?;
    let kind = match db::s(&r, 8)?.as_str() {
        "user" => "user",
        "client" => "client",
        "generator" => "generator",
        "access" => "access",
        _ => "service",
    };
    let (owner_id, key_id) = (db::opt(&r, 5), db::s(&r, 13)?);
    let (default_ns, default_env) = (db::opt(&r, 9), db::opt(&r, 10));
    let actor = format!("key:{}", db::s(&r, 0)?);
    // client keys are always tag-limited (empty = nothing readable); other kinds only when they have tags
    let key_tags: Vec<String> = serde_json::from_str(&db::s(&r, 11)?)?;
    let tags = (kind == "client" || (kind != "user" && !key_tags.is_empty())).then_some(key_tags);
    // a user key is its owner, live: later changes to the user's access apply to the key too
    let (perms, admin) = if kind == "user" {
        let owner = owner_id.as_deref().ok_or(AppError::Unauthorized)?;
        let u = find_user(&c, "id", owner)
            .await?
            .ok_or(AppError::Unauthorized)?;
        let perms = Perms {
            add_users: false,
            delete_users: false,
            approve: false,
            ..u.perms.clone()
        };
        (perms, u.is_admin())
    } else {
        let perms = Perms {
            namespaces: serde_json::from_str(&db::s(&r, 2)?)?,
            environments: serde_json::from_str(&db::s(&r, 3)?)?,
            edit_namespaces: serde_json::from_str(&db::s(&r, 6)?)?,
            edit_environments: serde_json::from_str(&db::s(&r, 7)?)?,
            write: role != "read",
            approval_envs: serde_json::from_str(&db::s(&r, 4)?)?,
            add_users: false,
            delete_users: false,
            approve: false,
            version_envs: vec![],
        };
        (perms, role == "admin")
    };
    Ok(Principal {
        actor,
        kind,
        key_id: Some(key_id),
        default_ns,
        default_env,
        tags,
        user: None,
        owner_id,
        perms,
        admin,
    })
}
/// Header stamped by `api::stamp_ip` (inbound copies are stripped) with the caller's address.
pub const IP_HEADER: &str = "x-abacus-client-ip";
/// An address or `addr/len`.
pub fn parse_net(s: &str) -> Option<(IpAddr, u8)> {
    let (a, len) = match s.trim().split_once('/') {
        Some((a, l)) => (a, Some(l.parse::<u8>().ok()?)),
        None => (s.trim(), None),
    };
    let ip: IpAddr = a.parse().ok()?;
    let max = if ip.is_ipv4() { 32 } else { 128 };
    let len = len.unwrap_or(max);
    (len <= max).then_some((ip, len))
}
fn bits(i: IpAddr) -> (u128, u32) {
    match i.to_canonical() {
        IpAddr::V4(a) => (u32::from(a) as u128, 32),
        IpAddr::V6(a) => (u128::from(a), 128),
    }
}
/// True when `ip` is inside any entry of `list` (empty list = anyone).
pub fn ip_allowed(list: &[String], ip: &str) -> bool {
    if list.is_empty() {
        return true;
    }
    let Ok(ip) = ip.parse::<IpAddr>() else {
        return false;
    };
    let (x, xb) = bits(ip);
    list.iter().filter_map(|n| parse_net(n)).any(|(n, len)| {
        let (n, nb) = bits(n);
        let len = len as u32;
        nb == xb && (len == 0 || (n ^ x) >> (nb - len) == 0)
    })
}
/// Everything except generator keys (mint only) and tag-restricted keys (evaluate only, client keys included).
pub async fn authenticate(s: &AppState, h: &HeaderMap) -> Result<Principal, AppError> {
    let p = authenticate_as(s, h, &["session", "user", "service", "access"]).await?;
    if p.tags.is_some() {
        return Err(AppError::Denied(
            "API keys limited to flag tags can only call /v1/evaluate".into(),
        ));
    }
    Ok(p)
}
/// For /v1/evaluate: like `authenticate`, plus tag-restricted and client keys.
pub async fn authenticate_eval(s: &AppState, h: &HeaderMap) -> Result<Principal, AppError> {
    authenticate_as(s, h, &["session", "user", "service", "access", "client"]).await
}
/// For /v1/access-tokens: generator keys only.
pub async fn authenticate_mint(s: &AppState, h: &HeaderMap) -> Result<Principal, AppError> {
    authenticate_as(s, h, &["generator"]).await
}
async fn authenticate_as(
    s: &AppState,
    h: &HeaderMap,
    allowed: &[&str],
) -> Result<Principal, AppError> {
    let p = authenticate_any(s, h).await?;
    if !allowed.contains(&p.kind) {
        return Err(AppError::Denied(format!(
            "{} API keys cannot call this endpoint",
            p.kind
        )));
    }
    if p.user.as_ref().is_some_and(|u| u.must_change_password) {
        return Err(AppError::PasswordChange);
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perms(ns: &[&str], env: &[&str], write: bool, appr: &[&str]) -> Perms {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Perms {
            namespaces: v(ns),
            environments: v(env),
            edit_namespaces: v(&["*"]),
            edit_environments: v(&["*"]),
            write,
            approval_envs: v(appr),
            add_users: false,
            delete_users: false,
            approve: false,
            version_envs: vec![],
        }
    }

    #[test]
    fn subset_rules() {
        let parent = perms(&["payments", "search"], &["dev", "uat"], true, &[]);
        assert!(perms(&["payments"], &["dev"], false, &[]).is_subset_of(&parent));
        assert!(
            !perms(&["*"], &["dev"], false, &[]).is_subset_of(&parent),
            "wildcard exceeds a named list"
        );
        assert!(!perms(&["other"], &["dev"], false, &[]).is_subset_of(&parent));
        assert!(!perms(&["payments"], &["prod"], false, &[]).is_subset_of(&parent));
        let ro = perms(&["payments"], &["dev"], false, &[]);
        assert!(
            !perms(&["payments"], &["dev"], true, &[]).is_subset_of(&ro),
            "cannot grant write you lack"
        );
        assert!(Perms::full().is_subset_of(&Perms::full()));
        assert!(!Perms::full().is_subset_of(&parent));
    }

    #[test]
    fn approval_requirements_are_inherited() {
        let parent = perms(&["*"], &["*"], true, &["prod"]);
        assert!(
            !perms(&["*"], &["*"], true, &[]).is_subset_of(&parent),
            "child may not shed the parent's approval requirement"
        );
        assert!(perms(&["*"], &["*"], true, &["prod", "uat"]).is_subset_of(&parent));
        assert!(perms(&["*"], &["*"], true, &["*"]).is_subset_of(&parent));
    }

    #[test]
    fn edit_scope_narrows_write_only() {
        let p = |perms| Principal {
            actor: "t".into(),
            kind: "service",
            key_id: None,
            default_ns: None,
            default_env: None,
            tags: None,
            user: None,
            owner_id: None,
            perms,
            admin: false,
        };
        let mut x = perms(&["*"], &["dev", "prod"], true, &[]);
        x.edit_environments = vec!["dev".into()];
        let a = p(x.clone());
        assert!(
            a.can_read("n", Some("prod"))
                && !a.can_write("n", Some("prod"))
                && a.can_write("n", Some("dev"))
        );
        assert!(
            !a.can_write("n", Some("*")),
            "deleting a flag needs edit access everywhere"
        );
        let mut parent = perms(&["*"], &["*"], true, &[]);
        parent.edit_environments = vec!["uat".into()];
        assert!(
            !x.is_subset_of(&parent),
            "edit scope cannot exceed the parent's"
        );
    }

    #[test]
    fn approve_cannot_be_granted_by_someone_without_it() {
        let mut child = perms(&["*"], &["*"], true, &[]);
        child.approve = true;
        assert!(!child.is_subset_of(&perms(&["*"], &["*"], true, &[])));
        assert!(child.is_subset_of(&Perms::full()));
    }

    #[test]
    fn ip_allow_list() {
        let l = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(ip_allowed(&[], "1.2.3.4"), "empty list = anyone");
        let a = l(&["10.0.0.0/8", "192.168.1.7", "2001:db8::/32"]);
        for ok in [
            "10.9.8.7",
            "192.168.1.7",
            "2001:db8:1::5",
            "::ffff:10.1.1.1",
        ] {
            assert!(ip_allowed(&a, ok), "{ok}");
        }
        for no in ["11.0.0.1", "192.168.1.8", "2001:db9::1", "garbage", ""] {
            assert!(!ip_allowed(&a, no), "{no}");
        }
        assert!(ip_allowed(&l(&["0.0.0.0/0"]), "8.8.8.8"));
        assert!(
            !ip_allowed(&l(&["0.0.0.0/0"]), "::1"),
            "families do not mix"
        );
        assert!(parse_net("10.0.0.0/33").is_none() && parse_net("x").is_none());
    }
    #[test]
    fn gravatar_hash_and_email_rules() {
        // the example address from Gravatar's own docs: case and surrounding spaces must not change the hash
        assert_eq!(
            gravatar_url(" MyEmailAddress@example.com "),
            "https://www.gravatar.com/avatar/0bc83cb571cd1c50ba6f3e8a78ef1346?s=160&d=mp"
        );
        assert_eq!(
            normalize_email(" Alice@Example.COM ").as_deref(),
            Some("alice@example.com")
        );
        for bad in [
            "",
            "alice",
            "@example.com",
            "alice@",
            "alice@localhost",
            "a b@x.io",
            "a@@x.io",
            "a@x.io.",
        ] {
            assert!(normalize_email(bad).is_none(), "{bad:?} should be rejected");
        }
    }
}
