//! Own test binary: it installs the global tracing subscriber, which must not race with other tests.
mod common;

use std::sync::{Arc, Mutex};

use abacus_flags_client::{Client, EvaluateOptions};
use common::fake;

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);
impl std::io::Write for Buf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn logging_levels_and_no_secrets() {
    let (url, _) = fake();
    let buf = Buf::default();
    let sink = buf.clone();
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .with_writer(move || sink.clone())
            .finish(),
    )
    .unwrap();

    let g = Client::builder(&url, "abg_gen")
        .environment("prod")
        .build()
        .unwrap();
    g.evaluate(
        "banner",
        &EvaluateOptions::default().set_subject_id("user-secret-42"),
    )
    .await
    .unwrap();
    let _ = g.evaluate("missing", &EvaluateOptions::default()).await; // 404: debug only
    let _ = Client::builder(&url, "abc_gone")
        .build()
        .unwrap()
        .authenticated_ping()
        .await; // 401: warn
    let _ = Client::builder("http://127.0.0.1:1", "abc_ok")
        .build()
        .unwrap()
        .ping()
        .await; // unreachable: warn

    let text = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
    let has = |level: &str, needle: &str| {
        text.lines()
            .any(|l| l.contains(level) && l.contains(needle))
    };
    assert!(has("INFO", "minted access key"), "{text}");
    assert!(
        has("DEBUG", "flag=banner") && has("DEBUG", "variant=true"),
        "{text}"
    );
    assert!(
        has("DEBUG", "/v1/evaluate") && has("DEBUG", "status=404"),
        "{text}"
    );
    assert!(
        has("WARN", "/v1/ping") && has("WARN", "status=401"),
        "{text}"
    );
    assert!(has("WARN", "failed") && has("WARN", "/healthz"), "{text}");
    for secret in ["abg_gen", "aba_1", "abc_gone", "abc_ok", "user-secret-42"] {
        assert!(!text.contains(secret), "{secret} leaked: {text}");
    }
}
