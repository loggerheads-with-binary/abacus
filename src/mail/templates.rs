use super::Outgoing;
use askama::Template;

/// Sent to a user an admin has just created. HTML (escaped) and plain text from the same data.
pub struct UserInvite {
    pub inviter_name: String,
    pub inviter_email: Option<String>,
    pub recipient_name: String,
    pub sign_in_url: String,
    pub username: String,
    pub password: String,
}

#[derive(Template)]
#[template(path = "mail/user_invite.html")]
struct Html<'a>(&'a UserInvite);

#[derive(Template)]
#[template(path = "mail/user_invite.txt")]
struct Text<'a>(&'a UserInvite);

impl UserInvite {
    pub fn into_message(self, to: String) -> Result<Outgoing, String> {
        let html = Html(&self).render().map_err(|e| e.to_string())?;
        let text = Text(&self).render().map_err(|e| e.to_string())?;
        Ok(Outgoing { to, subject: "You have been invited to Abacus".into(), html, text })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_renders_credentials_and_escapes_html() {
        let m = UserInvite {
            inviter_name: "<b>Eve</b>".into(),
            inviter_email: Some("eve@example.com".into()),
            recipient_name: "Bob".into(),
            sign_in_url: "https://abacus.example.com/login".into(),
            username: "bob".into(),
            password: "pw&<x>".into(),
        }
        .into_message("bob@example.com".into())
        .unwrap();
        assert!(m.html.contains("&#60;b&#62;Eve") && !m.html.contains("<b>Eve</b>"));
        assert!(m.html.contains("pw&#38;&#60;x&#62;") && !m.html.contains("pw&<x>"));
        assert!(m.text.contains("Password: pw&<x>") && m.text.contains("Sign In URL: https://abacus.example.com/login"));
        assert!(m.text.contains("<b>Eve</b> (eve@example.com)"));
    }
}
