//! Outgoing email, kept apart from the rest of the app.
//!
//! Built by default with both transports (Cargo features `email`, `email-smtp`, `email-ses`; either transport
//! feature may also be on alone). Sending needs `ABACUS_EMAIL_ENABLED=true`, and `ABACUS_EMAIL_TRANSPORT=smtp|ses`
//! picks the transport; it may be omitted only when a single transport is built in. All credentials come from
//! environment variables. Sending never blocks or fails the
//! request that triggered it: it runs in the background and failures are logged.
//! Which events send mail, and to whom, is decided in `crate::notice`; this module resolves addresses, applies
//! the CC rules and delivers.
#[cfg(not(any(feature = "email-smtp", feature = "email-ses")))]
compile_error!(
    "feature `email` needs at least one transport: enable `email-smtp` and/or `email-ses`"
);

mod templates;

#[cfg(feature = "email-ses")]
mod ses;
#[cfg(feature = "email-smtp")]
mod smtp;

use crate::{
    auth::normalize_email,
    error::AppError,
    notice::{self, Notice},
};
use libsql::{Connection, params};
use std::env;
use std::sync::Arc;

/// A rendered message, independent of how it is delivered.
pub struct Outgoing {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub subject: String,
    pub html: String,
    pub text: String,
}

enum Transport {
    #[cfg(feature = "email-smtp")]
    Smtp(Box<smtp::Smtp>),
    #[cfg(feature = "email-ses")]
    Ses(ses::Ses),
}

pub struct Mailer {
    from: String,
    /// Where "Sign in" links point: the dashboard origin.
    sign_in_url: String,
    transport: Transport,
}

fn truthy(v: &str) -> bool {
    matches!(
        v.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

pub(crate) fn var(k: &str) -> Option<String> {
    env::var(k)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl Mailer {
    /// None when `ABACUS_EMAIL_ENABLED` is off. Misconfiguration when it is on is an error, reported at startup.
    pub async fn from_env() -> Result<Option<Self>, String> {
        if !truthy(&var("ABACUS_EMAIL_ENABLED").unwrap_or_default()) {
            return Ok(None);
        }
        let from = var("ABACUS_EMAIL_FROM").ok_or("ABACUS_EMAIL_FROM is required when email is enabled (e.g. \"Abacus <noreply@example.com>\")")?;
        let origin = var("ABACUS_RP_ORIGIN").unwrap_or_else(|| "http://localhost:5173".into());
        let sign_in_url = format!("{}/login", origin.trim_end_matches('/'));
        let built: Vec<&str> = [
            cfg!(feature = "email-smtp").then_some("smtp"),
            cfg!(feature = "email-ses").then_some("ses"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let choice = match var("ABACUS_EMAIL_TRANSPORT") {
            Some(t) => t.to_ascii_lowercase(),
            None if built.len() == 1 => built[0].to_string(),
            None => {
                return Err(format!(
                    "both transports are built in; set ABACUS_EMAIL_TRANSPORT to one of: {}",
                    built.join(", ")
                ));
            }
        };
        let transport = match choice.as_str() {
            #[cfg(feature = "email-smtp")]
            "smtp" => Transport::Smtp(Box::new(smtp::Smtp::from_env()?)),
            #[cfg(feature = "email-ses")]
            "ses" => Transport::Ses(ses::Ses::from_env().await?),
            other => {
                return Err(format!(
                    "ABACUS_EMAIL_TRANSPORT '{other}' is not available in this build (built: {})",
                    built.join(", ")
                ));
            }
        };
        Ok(Some(Mailer {
            from,
            sign_in_url,
            transport,
        }))
    }

    async fn send(&self, m: Outgoing) -> Result<(), String> {
        match &self.transport {
            #[cfg(feature = "email-smtp")]
            Transport::Smtp(t) => t.send(&self.from, m).await,
            #[cfg(feature = "email-ses")]
            Transport::Ses(t) => t.send(&self.from, m).await,
        }
    }

    /// Sends a test message and waits for the transport's answer, so the caller can show the real error.
    pub async fn diagnostic(&self, to: String) -> Result<(), String> {
        let now = chrono::Utc::now().to_rfc3339();
        self.send(Outgoing {
            to: vec![to],
            cc: vec![],
            subject: "Abacus diagnostic test email".into(),
            html: format!("<p>This is a diagnostic test email from Abacus, sent at {now}.</p><p>If you can read it, outgoing email works.</p>"),
            text: format!("This is a diagnostic test email from Abacus, sent at {now}.\nIf you can read it, outgoing email works.\n"),
        })
        .await
    }

    /// Delivers one notification. Checks the event's switch, resolves recipients, adds CC addresses unless the
    /// event is password-related, and sends in the background. Errors are logged, never returned.
    pub async fn dispatch(self: &Arc<Self>, c: &Connection, n: Notice) {
        let key = n.key();
        match plan(c, &n, &self.sign_in_url).await {
            Ok(Some(m)) => {
                let me = self.clone();
                tokio::spawn(async move {
                    match me.send(m).await {
                        Ok(()) => tracing::info!(event = key, "email sent"),
                        Err(e) => tracing::error!(event = key, error = %e, "could not send email"),
                    }
                });
            }
            Ok(None) => {}
            Err(e) => tracing::error!(event = key, error = %e, "could not prepare email"),
        }
    }
}

/// The message for one notice, or None when the event is off or nobody can receive it. Recipients are resolved
/// here: To from the audience, CC from the audience plus the event and global CC lists (never for
/// password-related events), with each address listed once.
async fn plan(c: &Connection, n: &Notice, url: &str) -> Result<Option<Outgoing>, String> {
    let key = n.key();
    let st = notice::setting(c, key).await.map_err(err)?;
    if !st.enabled {
        return Ok(None);
    }
    let aud = n.audience(c).await.map_err(err)?;
    let to = addresses(c, &aud.to).await?;
    if to.is_empty() {
        return Ok(None);
    }
    let cc_allowed = notice::info(key).is_some_and(|i| i.cc_allowed);
    let mut cc = addresses(c, &aud.cc).await?;
    if cc_allowed {
        cc.extend(st.cc);
        cc.extend(notice::global_cc(c).await.map_err(err)?);
    }
    // one address, one copy: no duplicates, and nobody both To and CC
    let mut seen: Vec<String> = to.clone();
    cc.retain(|a| {
        let new = !seen.contains(a);
        seen.push(a.clone());
        new
    });
    let mut m = templates::render(n, url)?;
    m.to = to;
    m.cc = cc;
    Ok(Some(m))
}

fn err(e: AppError) -> String {
    format!("{e:?}")
}

/// Turns identifiers into deduplicated, lower-cased addresses. An identifier is a users.id, a username, or a raw
/// address. Users without an address are skipped.
async fn addresses(c: &Connection, ids: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = vec![];
    for id in ids {
        let found = if id.contains('@') {
            normalize_email(id)
        } else {
            let mut rows = c.query("SELECT email FROM users WHERE (id = ?1 OR username = ?1) AND email IS NOT NULL", params![id.as_str()]).await.map_err(|e| e.to_string())?;
            match rows.next().await.map_err(|e| e.to_string())? {
                Some(r) => r.get::<String>(0).ok().and_then(|e| normalize_email(&e)),
                None => None,
            }
        };
        if let Some(e) = found
            && !out.contains(&e)
        {
            out.push(e);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth::{Perms, UserRow},
        notice::{Added, Approval, FlagChange, Reset},
    };
    use libsql::Builder;

    /// Empty database with the real schema: init.sql, then every migration in order.
    async fn db() -> Connection {
        let d = Builder::new_local(":memory:").build().await.unwrap();
        let c = d.connect().unwrap();
        let root = env!("CARGO_MANIFEST_DIR");
        c.execute_batch(&std::fs::read_to_string(format!("{root}/init.sql")).unwrap())
            .await
            .unwrap();
        let mut files: Vec<_> = std::fs::read_dir(format!("{root}/migrations"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        for f in files {
            c.execute_batch(&std::fs::read_to_string(f).unwrap())
                .await
                .unwrap();
        }
        c.execute_batch(
            "INSERT OR IGNORE INTO namespaces(name, created_at) VALUES ('default', 't');
             INSERT OR IGNORE INTO environments(name, created_at, approvers, required_approvals) VALUES ('prod', 't', '[\"bob\"]', 1);
             INSERT OR IGNORE INTO users(id, username, role, namespaces, environments, created_at, email) VALUES
               ('id-root', 'root', 'super_admin', '[\"*\"]', '[\"*\"]', 't', 'root@x.io'),
               ('id-eve', 'eve', 'admin', '[\"*\"]', '[\"*\"]', 't', 'eve@x.io'),
               ('id-bob', 'bob', 'user', '[]', '[]', 't', 'bob@x.io'),
               ('id-carol', 'carol', 'user', '[]', '[]', 't', 'carol@x.io'),
               ('id-dan', 'dan', 'user', '[]', '[]', 't', NULL);
             INSERT OR IGNORE INTO flags(namespace, flag_key, kind, description, variants, created_at, created_by) VALUES ('default', 'beta', 'boolean', '', '[]', 't', 'id-carol');",
        )
        .await
        .unwrap();
        c
    }

    fn row(id: &str, name: &str, email: Option<&str>, role: &str) -> UserRow {
        UserRow {
            id: id.into(),
            username: name.into(),
            name: None,
            email: email.map(String::from),
            role: role.into(),
            perms: Perms::default(),
            must_change_password: false,
            has_password: true,
            created_by: None,
            created_at: "t".into(),
            last_login_at: None,
        }
    }

    async fn set(c: &Connection, sql: &str) {
        c.execute_batch(sql).await.unwrap();
    }

    fn flag_toggled() -> Notice {
        Notice::FlagToggled(FlagChange {
            ns: "default".into(),
            key: "beta".into(),
            env: Some("prod".into()),
            enabled: Some(false),
            by: "user:bob".into(),
            by_id: Some("id-bob".into()),
            created_by: Some("id-carol".into()),
        })
    }

    #[tokio::test]
    async fn event_off_by_default_sends_nothing() {
        let c = db().await;
        assert!(
            plan(&c, &flag_toggled(), "https://x/login")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn flag_toggle_goes_to_creator_and_updater_with_cc_once() {
        let c = db().await;
        set(&c, "INSERT INTO email_settings(event, enabled, cc) VALUES ('flag_toggled', 1, '[\"t@x.io\",\"carol@x.io\"]'), ('*', 1, '[\"g@x.io\",\"t@x.io\"]');").await;
        let m = plan(&c, &flag_toggle(), "https://x/login")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(m.to, vec!["carol@x.io", "bob@x.io"]);
        // carol is already To, so she is not CC'd; the duplicate t@x.io is listed once
        assert_eq!(m.cc, vec!["t@x.io", "g@x.io"]);
    }

    fn flag_toggle() -> Notice {
        flag_toggled()
    }

    #[tokio::test]
    async fn password_reset_never_copies_cc_and_reaches_the_user_only() {
        let c = db().await;
        set(&c, "INSERT INTO email_settings(event, enabled, cc) VALUES ('*', 1, '[\"g@x.io\"]'), ('password_reset', 1, '[\"p@x.io\"]');").await;
        let n = Notice::PasswordReset(Reset {
            user: row("id-bob", "bob", Some("bob@x.io"), "user"),
            password: "pw".into(),
        });
        let m = plan(&c, &n, "https://x/login").await.unwrap().unwrap();
        assert_eq!(m.to, vec!["bob@x.io"]);
        assert!(m.cc.is_empty());
    }

    #[tokio::test]
    async fn user_without_email_gets_nothing() {
        let c = db().await;
        set(
            &c,
            "INSERT INTO email_settings(event, enabled) VALUES ('password_reset', 1);",
        )
        .await;
        let n = Notice::PasswordReset(Reset {
            user: row("id-dan", "dan", None, "user"),
            password: "pw".into(),
        });
        assert!(plan(&c, &n, "https://x/login").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn approval_request_goes_to_approvers_with_requester_and_creator_in_cc() {
        let c = db().await;
        set(&c, "INSERT INTO email_settings(event, enabled) VALUES ('approval_requested', 1); INSERT INTO email_settings(event, cc) VALUES ('*', '[\"g@x.io\"]');").await;
        let a = Approval {
            id: "1".into(),
            ns: "default".into(),
            from: "uat".into(),
            to: "prod".into(),
            flags: vec!["beta".into()],
            reason: "ship".into(),
            by: "user:eve".into(),
            requester_id: Some("id-eve".into()),
            outcome: "",
            rollback_to: None,
        };
        let m = plan(&c, &Notice::ApprovalRequested(a), "https://x/login")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(m.to, vec!["bob@x.io"]);
        assert_eq!(m.cc, vec!["eve@x.io", "carol@x.io", "g@x.io"]);
    }

    #[tokio::test]
    async fn user_added_reaches_inviter_and_super_admins() {
        let c = db().await;
        let n = Notice::UserAdded(Added {
            inviter: row("id-eve", "eve", Some("eve@x.io"), "admin"),
            user: row("id-dan", "dan", None, "user"),
        });
        let m = plan(&c, &n, "https://x/login").await.unwrap().unwrap();
        assert_eq!(m.to, vec!["eve@x.io", "root@x.io"]);
    }
}
