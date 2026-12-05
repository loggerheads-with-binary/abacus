//! `abacus break-glass`: sets a new generated password for a super admin when the dashboard login is lost.
//! It runs against the database the server uses (compose: `docker compose run --rm api break-glass`).
//! The new password is printed once, the account must change it at next sign-in, and all its sessions end.

use crate::{
    db::{self, Target},
    error::AppError,
    users,
};
use libsql::params;
use rand::{Rng, distributions::Alphanumeric};
use serde_json::json;

const USAGE: &str =
    "usage: abacus break-glass [--username <name>]   (default: the first super admin)";

pub async fn run(args: &[String]) -> Result<(), AppError> {
    let username = match args {
        [] => None,
        [flag, name] if flag == "--username" => Some(name.as_str()),
        _ => return Err(AppError::BadRequest(USAGE.into())),
    };
    let url = std::env::var("ABACUS_DATABASE_URL").unwrap_or_else(|_| "abacus.db".into());
    let database = db::open(&url, std::env::var("ABACUS_DATABASE_TOKEN").ok()).await?;
    let c = db::connect(&database).await?;

    let mut rows = match username {
        Some(u) => c.query("SELECT id, username FROM users WHERE username = ?1", params![u]).await?,
        None => c.query("SELECT id, username FROM users WHERE role = 'super_admin' ORDER BY created_at LIMIT 1", ()).await?,
    };
    let Some(r) = rows.next().await? else {
        return Err(AppError::NotFound(
            username.map_or("no super admin exists".into(), |u| {
                format!("no user named '{u}'")
            }),
        ));
    };
    let (id, name) = (db::s(&r, 0)?, db::s(&r, 1)?);

    let password: String = rand::thread_rng()
        .sample_iter(Alphanumeric)
        .take(24)
        .map(char::from)
        .collect();
    let hash = users::hash_pw(password.clone()).await?;
    let tx = c.transaction().await?;
    tx.execute(
        "UPDATE users SET password_hash = ?1, must_change_password = 1 WHERE id = ?2",
        params![hash, id.as_str()],
    )
    .await?;
    tx.execute(
        "DELETE FROM sessions WHERE user_id = ?1",
        params![id.as_str()],
    )
    .await?;
    db::audit(
        &tx,
        "break-glass",
        "user.break_glass",
        Target::default(),
        None,
        Some(&json!({ "user": name })),
    )
    .await?;
    tx.commit().await?;

    println!("Password for '{name}' reset. Temporary password (shown once): {password}");
    println!("Sign in and set a new one. Its existing sessions have been ended.");
    Ok(())
}
