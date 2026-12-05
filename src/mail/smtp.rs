use super::{Outgoing, var};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::MultiPart,
    transport::smtp::authentication::Credentials,
};

/// ABACUS_SMTP_HOST, ABACUS_SMTP_PORT (default 587), ABACUS_SMTP_USER / ABACUS_SMTP_PASSWORD (optional),
/// ABACUS_SMTP_TLS = starttls (default) | tls (implicit TLS, usually port 465) | none (plain; only for a local relay).
pub struct Smtp(AsyncSmtpTransport<Tokio1Executor>);

impl Smtp {
    pub fn from_env() -> Result<Self, String> {
        let host =
            var("ABACUS_SMTP_HOST").ok_or("ABACUS_SMTP_HOST is required for the smtp transport")?;
        let tls = var("ABACUS_SMTP_TLS")
            .unwrap_or_else(|| "starttls".into())
            .to_ascii_lowercase();
        let mut b = match tls.as_str() {
            "starttls" => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host),
            "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(&host),
            "none" => Ok(AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(
                &host,
            )),
            other => {
                return Err(format!(
                    "ABACUS_SMTP_TLS '{other}': use starttls, tls or none"
                ));
            }
        }
        .map_err(|e| e.to_string())?;
        if let Some(p) = var("ABACUS_SMTP_PORT") {
            b = b.port(p.parse().map_err(|_| "ABACUS_SMTP_PORT must be a number")?);
        }
        match (var("ABACUS_SMTP_USER"), var("ABACUS_SMTP_PASSWORD")) {
            (Some(u), Some(p)) => b = b.credentials(Credentials::new(u, p)),
            (None, None) => {}
            _ => {
                return Err(
                    "ABACUS_SMTP_USER and ABACUS_SMTP_PASSWORD must be set together".into(),
                );
            }
        }
        Ok(Smtp(b.build()))
    }

    pub async fn send(&self, from: &str, m: Outgoing) -> Result<(), String> {
        let mut b = Message::builder()
            .from(
                from.parse()
                    .map_err(|e| format!("ABACUS_EMAIL_FROM: {e}"))?,
            )
            .subject(m.subject);
        for a in &m.to {
            b = b.to(a.parse().map_err(|e| format!("recipient: {e}"))?);
        }
        for a in &m.cc {
            b = b.cc(a.parse().map_err(|e| format!("cc: {e}"))?);
        }
        let msg = b
            .multipart(MultiPart::alternative_plain_html(m.text, m.html))
            .map_err(|e| e.to_string())?;
        self.0
            .send(msg)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
