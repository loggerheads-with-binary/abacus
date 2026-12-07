use abacus_flags_client::{blocking, Client, Error, EvaluateOptions, Kind};
use serde_json::{json, Value};

mod common;
use common::fake;

fn options() -> EvaluateOptions {
    EvaluateOptions::default()
        .set_subject_id("u1")
        .set_region("US-CA")
        .set_kind(Kind::Boolean)
}

fn expected_body() -> Value {
    json!({"flag": "banner", "environment": "prod", "subject_id": "u1", "region": "US-CA", "kind": "boolean"})
}

#[tokio::test]
async fn evaluate_sends_only_set_fields() {
    let (url, calls) = fake();
    let c = Client::builder(format!("{url}/"), "abc_ok")
        .environment("prod")
        .build()
        .unwrap();
    let r = c.evaluate("banner", &options()).await.unwrap();
    assert_eq!(
        (r.value, r.reason.as_str(), r.version),
        (json!(true), "static", 2)
    );
    let (path, auth, body) = calls.lock().unwrap()[0].clone();
    assert_eq!(
        (path.as_str(), auth.as_str()),
        ("/v1/evaluate", "Bearer abc_ok")
    );
    assert_eq!(body, expected_body());
}

#[tokio::test]
async fn error_status_and_message() {
    let (url, _) = fake();
    let c = Client::builder(&url, "abc_ok").build().unwrap();
    match c.evaluate("missing", &EvaluateOptions::default()).await {
        Err(Error::Api {
            status: 404,
            message,
        }) => assert_eq!(message, "flag not found"),
        other => panic!("{other:?}"),
    }
    let c = Client::builder(&url, "abc_bad").build().unwrap();
    assert!(matches!(
        c.evaluate("x", &EvaluateOptions::default()).await,
        Err(Error::Api { status: 401, .. })
    ));
}

#[tokio::test]
async fn generator_mints_once_and_reuses() {
    let (url, calls) = fake();
    let c = Client::builder(&url, "abg_gen")
        .environment("prod")
        .build()
        .unwrap();
    c.evaluate("a", &EvaluateOptions::default()).await.unwrap();
    c.evaluate("b", &EvaluateOptions::default()).await.unwrap();
    let c = calls.lock().unwrap();
    let paths: Vec<_> = c.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(paths, ["/v1/access-tokens", "/v1/evaluate", "/v1/evaluate"]);
    assert_eq!(
        (c[0].1.as_str(), c[1].1.as_str()),
        ("Bearer abg_gen", "Bearer aba_1")
    );
}

#[tokio::test]
async fn ping_needs_no_key_and_authenticated_ping_checks_it() {
    let (url, calls) = fake();
    let c = Client::builder(&url, "abc_ok").build().unwrap();
    c.ping().await.unwrap();
    c.authenticated_ping().await.unwrap();
    {
        let c = calls.lock().unwrap();
        assert_eq!((c[0].0.as_str(), c[0].1.as_str()), ("/healthz", ""));
        assert_eq!(
            (c[1].0.as_str(), c[1].1.as_str()),
            ("/v1/ping", "Bearer abc_ok")
        );
    }
    Client::builder(&url, "abg_gen")
        .build()
        .unwrap()
        .authenticated_ping()
        .await
        .unwrap();
    assert_eq!(
        calls.lock().unwrap().len(),
        3,
        "a generator key is tested directly, not minted"
    );
    let gone = Client::builder(&url, "abc_gone").build().unwrap();
    match gone.authenticated_ping().await {
        Err(Error::Api {
            status: 401,
            message,
        }) => assert_eq!(message, "key does not exist"),
        other => panic!("{other:?}"),
    }
    let down = Client::builder("http://127.0.0.1:1", "abc_ok")
        .build()
        .unwrap();
    assert!(matches!(down.ping().await, Err(Error::Transport(_))));
}

#[test]
fn blocking_client_has_the_same_behaviour() {
    let (url, calls) = fake();
    let c = blocking::Client::builder(&url, "abc_ok")
        .environment("prod")
        .build_blocking()
        .unwrap();
    let r = c.evaluate("banner", &options()).unwrap();
    assert_eq!(r.value, json!(true));
    assert_eq!(calls.lock().unwrap()[0].2, expected_body());
    assert!(matches!(
        c.evaluate("missing", &EvaluateOptions::default()),
        Err(Error::Api { status: 404, .. })
    ));
    c.ping().unwrap();
    c.authenticated_ping().unwrap();
    let gone = blocking::Client::builder(&url, "abc_gone")
        .build_blocking()
        .unwrap();
    assert!(matches!(
        gone.authenticated_ping(),
        Err(Error::Api { status: 401, .. })
    ));
    calls.lock().unwrap().clear();
    let g = blocking::Client::builder(&url, "abg_gen")
        .environment("prod")
        .build_blocking()
        .unwrap();
    g.evaluate("a", &EvaluateOptions::default()).unwrap();
    g.evaluate("b", &EvaluateOptions::default()).unwrap();
    assert_eq!(
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|x| x.0 == "/v1/access-tokens")
            .count(),
        1
    );
}

#[tokio::test]
async fn concurrent_generator_calls_mint_once() {
    let (url, calls) = fake();
    let c = Client::builder(&url, "abg_gen")
        .environment("prod")
        .build()
        .unwrap();
    let o = EvaluateOptions::default();
    let _ = tokio::join!(
        c.evaluate("a", &o),
        c.evaluate("b", &o),
        c.evaluate("c", &o),
        c.evaluate("d", &o)
    );
    let mints = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|x| x.0 == "/v1/access-tokens")
        .count();
    assert_eq!(mints, 1);
}

#[test]
fn concurrent_blocking_generator_calls_mint_once() {
    let (url, calls) = fake();
    let c = std::sync::Arc::new(
        blocking::Client::builder(&url, "abg_gen")
            .environment("prod")
            .build_blocking()
            .unwrap(),
    );
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let c = c.clone();
            std::thread::spawn(move || c.evaluate("a", &EvaluateOptions::default()).unwrap())
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let mints = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|x| x.0 == "/v1/access-tokens")
        .count();
    assert_eq!(mints, 1);
}
#[tokio::test]
async fn client_defaults_and_per_call_override() {
    let (url, calls) = fake();
    let c = Client::builder(format!("{url}/"), "abc_ok")
        .environment("prod")
        .country("US")
        .plan("free")
        .build()
        .unwrap();
    let o = EvaluateOptions::default().set_plan("pro").set_namespace("ns");
    c.evaluate("banner", &o).await.unwrap();
    let body = calls.lock().unwrap()[0].2.clone();
    assert_eq!(
        body,
        json!({"flag": "banner", "namespace": "ns", "environment": "prod", "country": "US", "plan": "pro"})
    );
}
