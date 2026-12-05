//! Outgoing email, kept apart from the rest of the app.
//!
//! Built by default with both transports (Cargo features `email`, `email-smtp`, `email-ses`; either transport
//! feature may also be on alone). Sending needs `ABACUS_EMAIL_ENABLED=true`, and `ABACUS_EMAIL_TRANSPORT=smtp|ses`
//! picks the transport; it may be omitted only when a single transport is built in. All credentials come from
//! environment variables. Sending never blocks or fails the
//! request that triggered it: it runs in the background and failures are logged.

#[cfg(not(any(feature = "email-smtp", feature = "email-ses")))]
compile_error!("feature `email` needs at least one transport: enable `email-smtp` and/or `email-ses`");

mod templates;
#[cfg(feature = "email-ses")]
mod ses;
#[cfg(feature = "email-smtp")]
mod smtp;

use crate::auth::UserRow;
use std::env;
use templates::UserInvite;

/// A rendered message, independent of how it is delivered.
pub struct Outgoing {
    pub to: String,
    pub subject: String,
    pub html: String,
    pub text: String,
}

enum Transport {
    #[cfg(feature = "email-smtp")]
    Smtp(smtp::Smtp),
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
    matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

pub(crate) fn var(k: &str) -> Option<String> {
    env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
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
        let built: Vec<&str> = [cfg!(feature = "email-smtp").then_some("smtp"), cfg!(feature = "email-ses").then_some("ses")].into_iter().flatten().collect();
        let choice = match var("ABACUS_EMAIL_TRANSPORT") {
            Some(t) => t.to_ascii_lowercase(),
            None if built.len() == 1 => built[0].to_string(),
            None => return Err(format!("both transports are built in; set ABACUS_EMAIL_TRANSPORT to one of: {}", built.join(", "))),
        };
        let transport = match choice.as_str() {
            #[cfg(feature = "email-smtp")]
            "smtp" => Transport::Smtp(smtp::Smtp::from_env()?),
            #[cfg(feature = "email-ses")]
            "ses" => Transport::Ses(ses::Ses::from_env().await?),
            other => return Err(format!("ABACUS_EMAIL_TRANSPORT '{other}' is not available in this build (built: {})", built.join(", "))),
        };
        Ok(Some(Mailer { from, sign_in_url, transport }))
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
            to,
            subject: "Abacus diagnostic test email".into(),
            html: format!("<p>This is a diagnostic test email from Abacus, sent at {now}.</p><p>If you can read it, outgoing email works.</p>"),
            text: format!("This is a diagnostic test email from Abacus, sent at {now}.\nIf you can read it, outgoing email works.\n"),
        })
        .await
    }

    /// Invitation to a newly created user, with their temporary credentials. Does nothing for a user without an email.
    /// Runs in the background; the outcome is only logged.
    pub fn user_invited(self: &std::sync::Arc<Self>, inviter: &UserRow, user: &UserRow, temp_password: &str) {
        let Some(to) = user.email.clone() else { return };
        let msg = UserInvite {
            inviter_name: inviter.name.clone().unwrap_or_else(|| inviter.username.clone()),
            inviter_email: inviter.email.clone(),
            recipient_name: user.name.clone().unwrap_or_else(|| user.username.clone()),
            sign_in_url: self.sign_in_url.clone(),
            username: user.username.clone(),
            password: temp_password.to_string(),
        }
        .into_message(to);
        let me = self.clone();
        tokio::spawn(async move {
            match msg {
                Ok(m) => match me.send(m).await {
                    Ok(()) => tracing::info!("invitation email sent"),
                    Err(e) => tracing::error!(error = %e, "could not send the invitation email"),
                },
                Err(e) => tracing::error!(error = %e, "could not render the invitation email"),
            }
        });
    }
}
