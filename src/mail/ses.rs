use super::{Outgoing, var};
use aws_sdk_sesv2::{
    Client,
    types::{Body, Content, Destination, EmailContent, Message},
};

/// Amazon SES v2, configured by env vars: ABACUS_SES_REGION, ABACUS_SES_ACCESS_KEY_ID + ABACUS_SES_SECRET_ACCESS_KEY
/// (+ optional ABACUS_SES_SESSION_TOKEN), optional ABACUS_SES_CONFIGURATION_SET. Anything unset falls back to the
/// standard AWS chain (AWS_* env vars, profile, instance/task role).
pub struct Ses {
    client: Client,
    config_set: Option<String>,
}

fn content(s: String) -> Result<Content, String> {
    Content::builder()
        .data(s)
        .charset("UTF-8")
        .build()
        .map_err(|e| e.to_string())
}

/// SES rejects an empty CC list, so the key is left out when there is no CC.
fn destination(to: Vec<String>, cc: Vec<String>) -> Destination {
    let d = Destination::builder().set_to_addresses(Some(to));
    if cc.is_empty() {
        d.build()
    } else {
        d.set_cc_addresses(Some(cc)).build()
    }
}

impl Ses {
    pub async fn from_env() -> Result<Self, String> {
        let mut loader = aws_config::defaults(aws_config::BehaviorVersion::latest());
        if let Some(r) = var("ABACUS_SES_REGION") {
            loader = loader.region(aws_config::Region::new(r));
        }
        match (
            var("ABACUS_SES_ACCESS_KEY_ID"),
            var("ABACUS_SES_SECRET_ACCESS_KEY"),
        ) {
            (Some(k), Some(s)) => {
                loader = loader.credentials_provider(aws_sdk_sesv2::config::Credentials::new(
                    k,
                    s,
                    var("ABACUS_SES_SESSION_TOKEN"),
                    None,
                    "abacus-env",
                ))
            }
            (None, None) => {}
            _ => return Err(
                "ABACUS_SES_ACCESS_KEY_ID and ABACUS_SES_SECRET_ACCESS_KEY must be set together"
                    .into(),
            ),
        }
        let cfg = loader.load().await;
        Ok(Ses {
            client: Client::new(&cfg),
            config_set: var("ABACUS_SES_CONFIGURATION_SET"),
        })
    }

    pub async fn send(&self, from: &str, m: Outgoing) -> Result<(), String> {
        let body = Body::builder()
            .html(content(m.html)?)
            .text(content(m.text)?)
            .build();
        let message = Message::builder()
            .subject(content(m.subject)?)
            .body(body)
            .build();
        self.client
            .send_email()
            .from_email_address(from)
            .destination(destination(m.to, m.cc))
            .content(EmailContent::builder().simple(message).build())
            .set_configuration_set_name(self.config_set.clone())
            .send()
            .await
            .map(|_| ())
            .map_err(|e| aws_sdk_sesv2::error::DisplayErrorContext(e).to_string())
    }
}
