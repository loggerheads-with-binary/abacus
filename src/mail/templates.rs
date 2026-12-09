//! Askama templates for each notification. Event `<key>` renders `templates/mail/<key>/template.html` (HTML,
//! escaped, extends `mail/_layout.html`) and `template.txt` (plain text) from the same data.
use super::Outgoing;
use crate::notice::*;
use askama::Template;

/// Two templates for one event: HTML and text. `d` is the data, `url` the dashboard sign-in link.
macro_rules! email {
    ($html:ident, $text:ident, $data:ty, $html_path:literal, $text_path:literal) => {
        #[derive(Template)]
        #[template(path = $html_path)]
        struct $html<'a> {
            d: &'a $data,
            url: &'a str,
        }
        #[derive(Template)]
        #[template(path = $text_path)]
        struct $text<'a> {
            d: &'a $data,
            url: &'a str,
        }
    };
}

email!(
    InviteH,
    InviteT,
    Invite,
    "mail/user_invite/template.html",
    "mail/user_invite/template.txt"
);
email!(
    AddedH,
    AddedT,
    Added,
    "mail/user_added/template.html",
    "mail/user_added/template.txt"
);
email!(
    ResetH,
    ResetT,
    Reset,
    "mail/password_reset/template.html",
    "mail/password_reset/template.txt"
);
email!(
    PwChangedH,
    PwChangedT,
    Account,
    "mail/password_changed/template.html",
    "mail/password_changed/template.txt"
);
email!(
    PasskeyAddedH,
    PasskeyAddedT,
    PasskeyChange,
    "mail/passkey_added/template.html",
    "mail/passkey_added/template.txt"
);
email!(
    PasskeyRemovedH,
    PasskeyRemovedT,
    PasskeyChange,
    "mail/passkey_removed/template.html",
    "mail/passkey_removed/template.txt"
);
email!(
    PasskeyOnlyH,
    PasskeyOnlyT,
    Account,
    "mail/passkey_only/template.html",
    "mail/passkey_only/template.txt"
);
email!(
    FlagToggledH,
    FlagToggledT,
    FlagChange,
    "mail/flag_toggled/template.html",
    "mail/flag_toggled/template.txt"
);
email!(
    FlagConfigH,
    FlagConfigT,
    FlagChange,
    "mail/flag_config_updated/template.html",
    "mail/flag_config_updated/template.txt"
);
email!(
    FlagDeletedH,
    FlagDeletedT,
    FlagChange,
    "mail/flag_deleted/template.html",
    "mail/flag_deleted/template.txt"
);
email!(
    ResourceH,
    ResourceT,
    Resource,
    "mail/resource_saved/template.html",
    "mail/resource_saved/template.txt"
);
email!(
    RollbackAppliedH,
    RollbackAppliedT,
    Rollback,
    "mail/rollback_applied/template.html",
    "mail/rollback_applied/template.txt"
);
email!(
    RollbackReqH,
    RollbackReqT,
    Approval,
    "mail/rollback_requested/template.html",
    "mail/rollback_requested/template.txt"
);
email!(
    RollbackOkH,
    RollbackOkT,
    Approval,
    "mail/rollback_approved/template.html",
    "mail/rollback_approved/template.txt"
);
email!(
    RollbackClosedH,
    RollbackClosedT,
    Approval,
    "mail/rollback_closed/template.html",
    "mail/rollback_closed/template.txt"
);
email!(
    ApprovalReqH,
    ApprovalReqT,
    Approval,
    "mail/approval_requested/template.html",
    "mail/approval_requested/template.txt"
);
email!(
    ApprovalOkH,
    ApprovalOkT,
    Approval,
    "mail/approval_approved/template.html",
    "mail/approval_approved/template.txt"
);
email!(
    ApprovalClosedH,
    ApprovalClosedT,
    Approval,
    "mail/approval_closed/template.html",
    "mail/approval_closed/template.txt"
);
email!(
    ApiKeyH,
    ApiKeyT,
    ApiKey,
    "mail/api_key_changed/template.html",
    "mail/api_key_changed/template.txt"
);
email!(
    AccessH,
    AccessT,
    Access,
    "mail/user_access_changed/template.html",
    "mail/user_access_changed/template.txt"
);
email!(
    DeletedH,
    DeletedT,
    Deleted,
    "mail/user_deleted/template.html",
    "mail/user_deleted/template.txt"
);

fn both(subject: String, h: impl Template, t: impl Template) -> Result<Outgoing, String> {
    Ok(Outgoing {
        to: vec![],
        cc: vec![],
        subject,
        html: h.render().map_err(|e| e.to_string())?,
        text: t.render().map_err(|e| e.to_string())?,
    })
}

/// Subject and both bodies for one notice. Recipients are filled in by the caller.
pub fn render(n: &Notice, url: &str) -> Result<Outgoing, String> {
    match n {
        Notice::UserInvited(d) => both(
            "You have been invited to Abacus".into(),
            InviteH { d, url },
            InviteT { d, url },
        ),
        Notice::UserAdded(d) => both(
            format!(
                "{} added {} to Abacus",
                d.inviter.display_name(),
                d.user.username
            ),
            AddedH { d, url },
            AddedT { d, url },
        ),
        Notice::PasswordReset(d) => both(
            "Your Abacus password was reset".into(),
            ResetH { d, url },
            ResetT { d, url },
        ),
        Notice::PasswordChanged(d) => both(
            "Your Abacus password was changed".into(),
            PwChangedH { d, url },
            PwChangedT { d, url },
        ),
        Notice::PasskeyAdded(d) => both(
            "A passkey was added to your Abacus account".into(),
            PasskeyAddedH { d, url },
            PasskeyAddedT { d, url },
        ),
        Notice::PasskeyRemoved(d) => both(
            "A passkey was removed from your Abacus account".into(),
            PasskeyRemovedH { d, url },
            PasskeyRemovedT { d, url },
        ),
        Notice::PasskeyOnly(d) => both(
            "Your Abacus account now signs in with passkeys only".into(),
            PasskeyOnlyH { d, url },
            PasskeyOnlyT { d, url },
        ),
        Notice::FlagToggled(d) => both(
            format!("Flag {} {}", d.target(), d.state()),
            FlagToggledH { d, url },
            FlagToggledT { d, url },
        ),
        Notice::FlagConfigUpdated(d) => both(
            format!("Flag {} updated", d.target()),
            FlagConfigH { d, url },
            FlagConfigT { d, url },
        ),
        Notice::FlagDeleted(d) => both(
            format!("Flag {} deleted", d.target()),
            FlagDeletedH { d, url },
            FlagDeletedT { d, url },
        ),
        Notice::ResourceSaved(d) => both(
            format!("{} {}", d.label(), d.verb()),
            ResourceH { d, url },
            ResourceT { d, url },
        ),
        Notice::RollbackApplied(d) => both(
            format!(
                "{}/{} rolled back to v{} in {}",
                d.ns, d.key, d.restored, d.env
            ),
            RollbackAppliedH { d, url },
            RollbackAppliedT { d, url },
        ),
        Notice::RollbackRequested(d) => both(
            format!(
                "Rollback approval needed: {} in {} to v{}",
                d.flags_text(),
                d.to,
                d.rollback_label()
            ),
            RollbackReqH { d, url },
            RollbackReqT { d, url },
        ),
        Notice::RollbackApproved(d) => both(
            format!(
                "Rollback approved: {} in {} to v{}",
                d.flags_text(),
                d.to,
                d.rollback_label()
            ),
            RollbackOkH { d, url },
            RollbackOkT { d, url },
        ),
        Notice::RollbackClosed(d) => both(
            format!(
                "Rollback {}: {} in {} to v{}",
                d.outcome,
                d.flags_text(),
                d.to,
                d.rollback_label()
            ),
            RollbackClosedH { d, url },
            RollbackClosedT { d, url },
        ),
        Notice::ApprovalRequested(d) => both(
            format!(
                "Approval needed: {} {} -> {} in {}",
                d.flags_text(),
                d.from,
                d.to,
                d.ns
            ),
            ApprovalReqH { d, url },
            ApprovalReqT { d, url },
        ),
        Notice::ApprovalApproved(d) => both(
            format!(
                "Promotion approved: {} {} -> {} in {}",
                d.flags_text(),
                d.from,
                d.to,
                d.ns
            ),
            ApprovalOkH { d, url },
            ApprovalOkT { d, url },
        ),
        Notice::ApprovalClosed(d) => both(
            format!(
                "Promotion {}: {} {} -> {} in {}",
                d.outcome,
                d.flags_text(),
                d.from,
                d.to,
                d.ns
            ),
            ApprovalClosedH { d, url },
            ApprovalClosedT { d, url },
        ),
        Notice::ApiKeyChanged(d) => both(
            format!("API key {} {}", d.name, d.action),
            ApiKeyH { d, url },
            ApiKeyT { d, url },
        ),
        Notice::UserAccessChanged(d) => both(
            format!("Approve access {}", d.verb()),
            AccessH { d, url },
            AccessT { d, url },
        ),
        Notice::UserDeleted(d) => both(
            "Your Abacus account was deleted".into(),
            DeletedH { d, url },
            DeletedT { d, url },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{Perms, UserRow};

    fn user(name: &str, email: Option<&str>) -> UserRow {
        UserRow {
            id: format!("id-{name}"),
            username: name.into(),
            name: None,
            email: email.map(String::from),
            role: "user".into(),
            perms: Perms::default(),
            must_change_password: false,
            has_password: true,
            created_by: None,
            created_at: String::new(),
            last_login_at: None,
        }
    }

    #[test]
    fn invite_renders_credentials_and_escapes_html() {
        let n = Notice::UserInvited(Invite {
            inviter: UserRow {
                name: Some("<b>Eve</b>".into()),
                ..user("eve", Some("eve@example.com"))
            },
            user: user("bob", None),
            password: "pw&<x>".into(),
        });
        let m = render(&n, "https://abacus.example.com/login").unwrap();
        assert!(m.html.contains("&#60;b&#62;Eve") && !m.html.contains("<b>Eve</b>"));
        assert!(m.html.contains("pw&#38;&#60;x&#62;") && !m.html.contains("pw&<x>"));
        assert!(
            m.text.contains("Temporary password: pw&<x>")
                && m.text.contains("Sign in: https://abacus.example.com/login")
        );
        assert!(m.text.contains("<b>Eve</b> (eve@example.com)"));
    }

    #[test]
    fn every_event_renders_with_its_template() {
        let u = || user("bob", Some("bob@example.com"));
        let f = || FlagChange {
            ns: "default".into(),
            key: "beta".into(),
            env: Some("prod".into()),
            enabled: Some(false),
            by: "user:alice".into(),
            by_id: None,
            created_by: None,
        };
        let a = || Approval {
            id: "1".into(),
            ns: "default".into(),
            from: "uat".into(),
            to: "prod".into(),
            flags: vec!["beta".into()],
            reason: "ship".into(),
            by: "user:alice".into(),
            requester_id: None,
            outcome: "rejected",
            rollback_to: None,
        };
        let all = [
            Notice::UserInvited(Invite {
                inviter: user("eve", None),
                user: u(),
                password: "pw".into(),
            }),
            Notice::UserAdded(Added {
                inviter: user("eve", None),
                user: u(),
            }),
            Notice::PasswordReset(Reset {
                user: u(),
                password: "pw".into(),
            }),
            Notice::PasswordChanged(Account { user: u() }),
            Notice::PasskeyAdded(PasskeyChange {
                user: u(),
                name: "laptop".into(),
            }),
            Notice::PasskeyRemoved(PasskeyChange {
                user: u(),
                name: "laptop".into(),
            }),
            Notice::PasskeyOnly(Account { user: u() }),
            Notice::FlagToggled(f()),
            Notice::FlagConfigUpdated(FlagChange {
                enabled: None,
                ..f()
            }),
            Notice::FlagDeleted(FlagChange { env: None, ..f() }),
            Notice::ResourceSaved(Resource {
                kind: "tag",
                name: "release".into(),
                scope: None,
                created: true,
                by: "user:alice".into(),
                by_id: None,
                created_by: None,
            }),
            Notice::RollbackApplied(Rollback {
                ns: "default".into(),
                key: "checkout".into(),
                env: "prod".into(),
                restored: 4,
                version: 8,
                reason: "bad deploy".into(),
                by: "user:alice".into(),
                by_id: None,
                created_by: None,
            }),
            Notice::RollbackRequested(Approval {
                outcome: "",
                rollback_to: Some(4),
                ..a()
            }),
            Notice::RollbackApproved(Approval {
                outcome: "",
                rollback_to: Some(4),
                ..a()
            }),
            Notice::RollbackClosed(Approval {
                rollback_to: Some(4),
                ..a()
            }),
            Notice::ApprovalRequested(Approval { outcome: "", ..a() }),
            Notice::ApprovalApproved(Approval { outcome: "", ..a() }),
            Notice::ApprovalClosed(a()),
            Notice::ApiKeyChanged(ApiKey {
                name: "ci".into(),
                action: "revoked",
                by: "user:alice".into(),
                owner_id: None,
            }),
            Notice::UserAccessChanged(Access {
                user: u(),
                granted: true,
            }),
            Notice::UserDeleted(Deleted {
                username: "bob".into(),
                name: None,
                email: None,
            }),
        ];
        assert_eq!(
            all.len(),
            EVENTS.len(),
            "every event needs a notice and a template"
        );
        for n in &all {
            let m = render(n, "https://x/login").unwrap_or_else(|e| panic!("{}: {e}", n.key()));
            assert!(
                !m.subject.is_empty()
                    && m.html.contains("Open Abacus")
                    && m.text.contains("Abacus"),
                "{}",
                n.key()
            );
        }
    }
}
