//! WebAuthn passkeys. A user may hold many; login by passkey needs no password.
//! Ceremony state lives in `auth_challenges` (single use, 5 min), so any instance can finish what another started.

use crate::{
    AppState,
    api::{R, bad},
    auth::*,
    db::{self, Target},
    error::AppError,
    notice::{self, Notice, PasskeyChange},
    users::session_response,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{delete, get, post},
};
use chrono::{DateTime, Duration, Utc};
use libsql::{Connection, params};
use serde::Deserialize;
use serde_json::json;
use webauthn_rs::prelude::{
    CreationChallengeResponse, CredentialID, DiscoverableAuthentication, DiscoverableKey, Passkey,
    PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential, Uuid,
};

/// webauthn-rs only asks for a "discouraged" resident key, but conditional login needs the passkey stored
/// on the device, so registration must require it.
fn discoverable(mut ccr: CreationChallengeResponse) -> CreationChallengeResponse {
    let sel = ccr
        .public_key
        .authenticator_selection
        .get_or_insert_with(Default::default);
    // the enum isn't re-exported by webauthn-rs, so set it from its wire value
    sel.resident_key = serde_json::from_value(json!("required")).ok();
    sel.require_resident_key = true;
    ccr
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/me/passkeys", get(list))
        .route("/v1/me/passkeys/register/start", post(register_start))
        .route("/v1/me/passkeys/register/finish", post(register_finish))
        .route("/v1/me/passkeys/:id", delete(remove))
        .route("/v1/auth/passkey/start", post(login_start))
        .route("/v1/auth/passkey/finish", post(login_finish))
}

async fn save_challenge(
    c: &Connection,
    user_id: &str,
    kind: &str,
    state: String,
) -> Result<String, AppError> {
    let id = Uuid::new_v4().to_string();
    c.execute(
        "DELETE FROM auth_challenges WHERE expires_at < ?1",
        params![now_ms()],
    )
    .await?;
    c.execute(
        "INSERT INTO auth_challenges(id, user_id, kind, state, expires_at) VALUES (?1,?2,?3,?4,?5)",
        params![
            id.as_str(),
            user_id,
            kind,
            state,
            ts(Utc::now() + Duration::minutes(5))
        ],
    )
    .await?;
    Ok(id)
}

/// Returns (user_id, state) and burns the challenge, whether or not it turns out to be valid.
async fn take_challenge(
    c: &Connection,
    id: &str,
    kind: &str,
) -> Result<(String, String), AppError> {
    let mut rows = c
        .query(
            "SELECT user_id, state, expires_at FROM auth_challenges WHERE id = ?1 AND kind = ?2",
            params![id, kind],
        )
        .await?;
    let r = rows
        .next()
        .await?
        .ok_or_else(|| bad("unknown or expired challenge"))?;
    c.execute("DELETE FROM auth_challenges WHERE id = ?1", params![id])
        .await?;
    let exp = DateTime::parse_from_rfc3339(&db::s(&r, 2)?)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    if exp < Utc::now() {
        return Err(bad("unknown or expired challenge"));
    }
    Ok((db::s(&r, 0)?, db::s(&r, 1)?))
}

async fn load_passkeys(c: &Connection, user_id: &str) -> Result<Vec<(String, Passkey)>, AppError> {
    let mut rows = c
        .query(
            "SELECT id, credential FROM passkeys WHERE user_id = ?1 ORDER BY created_at",
            params![user_id],
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push((db::s(&r, 0)?, serde_json::from_str(&db::s(&r, 1)?)?));
    }
    Ok(out)
}

// ---------- manage own passkeys ----------

async fn list(State(s): State<AppState>, h: HeaderMap) -> R {
    let p = authenticate_any(&s, &h).await?;
    let u = p.user()?;
    let c = db::connect(&s.db).await?;
    let mut rows = c.query("SELECT id, name, created_at, last_used_at FROM passkeys WHERE user_id = ?1 ORDER BY created_at", params![u.id.as_str()]).await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(json!({ "id": db::s(&r, 0)?, "name": db::s(&r, 1)?, "created_at": db::s(&r, 2)?, "last_used_at": db::opt(&r, 3) }));
    }
    Ok(Json(json!(out)))
}

async fn remove(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R {
    let p = authenticate_any(&s, &h).await?;
    let u = p.user()?;
    let c = db::connect(&s.db).await?;
    if !u.has_password && load_passkeys(&c, &u.id).await?.len() <= 1 {
        return Err(bad("this is your only way to log in: set a password first"));
    }
    let mut rows = c
        .query(
            "SELECT name FROM passkeys WHERE id = ?1 AND user_id = ?2",
            params![id.as_str(), u.id.as_str()],
        )
        .await?;
    let Some(r) = rows.next().await? else {
        return Err(AppError::NotFound("passkey not found".into()));
    };
    let name = crate::db::s(&r, 0)?;
    drop(rows);
    c.execute(
        "DELETE FROM passkeys WHERE id = ?1 AND user_id = ?2",
        params![id.as_str(), u.id.as_str()],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "passkey.remove",
        Target::default(),
        None,
        None,
    )
    .await?;
    notice::send(
        &s,
        &c,
        Notice::PasskeyRemoved(PasskeyChange {
            user: u.clone(),
            name,
        }),
    )
    .await;
    Ok(Json(json!({ "deleted": id })))
}

// ---------- register (logged-in user) ----------

async fn register_start(State(s): State<AppState>, h: HeaderMap) -> R {
    let p = authenticate_any(&s, &h).await?;
    let u = p.user()?;
    let c = db::connect(&s.db).await?;
    let exclude: Vec<CredentialID> = load_passkeys(&c, &u.id)
        .await?
        .iter()
        .map(|(_, pk)| pk.cred_id().clone())
        .collect();
    let uuid = Uuid::parse_str(&u.id).map_err(|e| AppError::Internal(e.to_string()))?;
    let (options, state) =
        s.webauthn
            .start_passkey_registration(uuid, &u.username, &u.username, Some(exclude))?;
    let options = discoverable(options);
    let challenge_id =
        save_challenge(&c, &u.id, "register", serde_json::to_string(&state)?).await?;
    Ok(Json(
        json!({ "challenge_id": challenge_id, "options": options }),
    ))
}

#[derive(Deserialize)]
struct RegisterFinish {
    challenge_id: String,
    name: Option<String>,
    credential: RegisterPublicKeyCredential,
}

async fn register_finish(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<RegisterFinish>,
) -> R {
    let p = authenticate_any(&s, &h).await?;
    let u = p.user()?;
    let c = db::connect(&s.db).await?;
    let (owner, state) = take_challenge(&c, &b.challenge_id, "register").await?;
    if owner != u.id {
        return Err(AppError::Forbidden);
    }
    let state: PasskeyRegistration = serde_json::from_str(&state)?;
    let passkey = s
        .webauthn
        .finish_passkey_registration(&b.credential, &state)?;
    let cred_id = serde_json::to_value(passkey.cred_id())?
        .as_str()
        .unwrap_or_default()
        .to_string();
    let id = Uuid::new_v4().to_string();
    let name = b
        .name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "passkey".into());
    c.execute(
        "INSERT INTO passkeys(id, user_id, cred_id, name, credential, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
        params![id.as_str(), u.id.as_str(), cred_id, name.as_str(), serde_json::to_string(&passkey)?, now_ms()],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "passkey.add",
        Target::default(),
        None,
        Some(&json!({ "name": name })),
    )
    .await?;
    notice::send(
        &s,
        &c,
        Notice::PasskeyAdded(PasskeyChange {
            user: u.clone(),
            name: name.clone(),
        }),
    )
    .await;
    Ok(Json(json!({ "id": id, "name": name })))
}

// ---------- login (public, no username) ----------
// Discoverable login: the browser offers this site's passkeys itself, so nobody types a username.
// The login page also starts it in conditional mode, so passkeys appear in the username field's autofill.

async fn login_start(State(s): State<AppState>) -> R {
    let c = db::connect(&s.db).await?;
    let (options, state) = s.webauthn.start_discoverable_authentication()?;
    // no account yet: the credential identifies it at finish
    let challenge_id = save_challenge(&c, "", "login", serde_json::to_string(&state)?).await?;
    Ok(Json(
        json!({ "challenge_id": challenge_id, "options": options }),
    ))
}

#[derive(Deserialize)]
struct LoginFinish {
    challenge_id: String,
    credential: PublicKeyCredential,
}

async fn login_finish(State(s): State<AppState>, Json(b): Json<LoginFinish>) -> R {
    let c = db::connect(&s.db).await?;
    let (_, state) = take_challenge(&c, &b.challenge_id, "login").await?;
    let state: DiscoverableAuthentication = serde_json::from_str(&state)?;
    // the credential id names the passkey, and so the account, before the signature is checked
    let mut rows = c
        .query(
            "SELECT user_id FROM passkeys WHERE cred_id = ?1",
            params![b.credential.id.as_str()],
        )
        .await?;
    let user_id = rows
        .next()
        .await?
        .map(|r| db::s(&r, 0))
        .transpose()?
        .ok_or(AppError::InvalidCredentials)?;
    let keys: Vec<DiscoverableKey> = load_passkeys(&c, &user_id)
        .await?
        .into_iter()
        .map(|(_, pk)| DiscoverableKey::from(pk))
        .collect();
    let result = s
        .webauthn
        .finish_discoverable_authentication(&b.credential, state, &keys)
        .map_err(|e| {
            tracing::warn!(error = ?e, "passkey login failed");
            AppError::InvalidCredentials
        })?;
    // persist the signature counter / backup state for the credential that was used
    for (row_id, mut pk) in load_passkeys(&c, &user_id).await? {
        if let Some(changed) = pk.update_credential(&result) {
            if changed {
                c.execute(
                    "UPDATE passkeys SET credential = ?1, last_used_at = ?2 WHERE id = ?3",
                    params![serde_json::to_string(&pk)?, now_ms(), row_id],
                )
                .await?;
            } else {
                c.execute(
                    "UPDATE passkeys SET last_used_at = ?1 WHERE id = ?2",
                    params![now_ms(), row_id],
                )
                .await?;
            }
        }
    }
    session_response(&s, &c, &user_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Serialize, de::DeserializeOwned};
    use webauthn_rs::{WebauthnBuilder, prelude::Url};

    /// What the DB does to ceremony state and credentials between requests.
    fn stored<T: Serialize + DeserializeOwned>(v: &T) -> T {
        serde_json::from_str(&serde_json::to_string(v).unwrap()).unwrap()
    }

    /// SoftPasskey can't create or use resident keys, so a full device round trip isn't possible here.
    /// This checks what the server controls: registration requires a resident key, and discoverable login
    /// sends no allowCredentials, and its state survives the database round trip.
    #[test]
    fn discoverable_options_and_state_roundtrip() {
        let origin = Url::parse("http://localhost:5173").unwrap();
        let wa = WebauthnBuilder::new("localhost", &origin)
            .unwrap()
            .build()
            .unwrap();

        let (ccr, _) = wa
            .start_passkey_registration(Uuid::new_v4(), "bob", "bob", None)
            .unwrap();
        let sel = discoverable(ccr)
            .public_key
            .authenticator_selection
            .unwrap();
        assert!(sel.require_resident_key);
        assert_eq!(
            serde_json::to_value(sel.resident_key).unwrap(),
            json!("required")
        );

        let (rcr, state) = wa.start_discoverable_authentication().unwrap();
        assert!(
            rcr.public_key.allow_credentials.is_empty(),
            "no username means no allowCredentials"
        );
        let _: DiscoverableAuthentication = stored(&state);
    }
}
