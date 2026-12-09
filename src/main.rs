mod accesslog;
mod api;
mod approvals;
mod auth;
mod break_glass;
mod cache;
mod db;
mod error;
mod eval;
mod geo;
mod keys;
#[cfg(feature = "email")]
mod mail;
mod model;
mod notice;
mod paging;
mod passkeys;
mod plans;
mod schemas;
mod segments;
mod system;
mod tags;
mod users;
mod versions;

use axum::http::{HeaderValue, Method, header};
use std::{env, sync::Arc};
use tower_http::cors::CorsLayer;
use tracing_subscriber::EnvFilter;
use webauthn_rs::{Webauthn, WebauthnBuilder, prelude::Url};

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<libsql::Database>,
    pub cache: cache::Cache,
    pub access: accesslog::Log,
    pub webauthn: Arc<Webauthn>,
    /// Some only when built with `email` and `ABACUS_EMAIL_ENABLED` is on.
    #[cfg(feature = "email")]
    pub mail: Option<Arc<mail::Mailer>>,
    pub session_ttl_hours: i64,
}

fn var(k: &str, default: &str) -> String {
    env::var(k).unwrap_or_else(|_| default.into())
}

/// ABACUS_CORS_HEADERS: request headers browsers may send, comma-separated.
fn cors_headers() -> Vec<header::HeaderName> {
    var(
        "ABACUS_CORS_HEADERS",
        "Authorization,Content-Type,X-API-Key,X-Client-Name",
    )
    .split(',')
    .map(str::trim)
    .filter(|h| !h.is_empty())
    .map(|h| {
        h.parse()
            .unwrap_or_else(|_| panic!("ABACUS_CORS_HEADERS: '{h}' is not a header name"))
    })
    .collect()
}
/// ABACUS_ENABLE_REDIS=true turns the flag cache on. It uses ABACUS_REDIS_URL when set, otherwise the bundled
/// Redis (ABACUS_BUNDLED_REDIS_URL: compose points it at the redis service; natively it is localhost).
async fn redis_cache() -> cache::Cache {
    let enabled = matches!(
        var("ABACUS_ENABLE_REDIS", "false")
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "on"
    );
    let url = env::var("ABACUS_REDIS_URL").ok().filter(|u| !u.is_empty());
    if !enabled {
        if url.is_some() {
            tracing::warn!(
                "ABACUS_REDIS_URL is set but ABACUS_ENABLE_REDIS is off, so the cache stays off"
            );
        }
        return cache::Cache::disabled();
    }
    let bundled = url.is_none();
    let url = url.unwrap_or_else(|| var("ABACUS_BUNDLED_REDIS_URL", "redis://127.0.0.1:6379"));
    match cache::Cache::connect(&url, cache::ttl_from_env()).await {
        Ok(c) => {
            tracing::info!(bundled, "redis flag cache enabled");
            c
        }
        // the URL may carry credentials, so only the error is logged
        Err(e) => {
            tracing::error!(error = %e, bundled, "ABACUS_ENABLE_REDIS is on but Redis is unreachable");
            std::process::exit(1);
        }
    }
}

/// `abacus healthcheck`: GET /healthz on this container's own port. Exit 0 = healthy. For Docker's HEALTHCHECK (the image has no curl).
async fn healthcheck() -> i32 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let bind =
        env::var("ABACUS_BIND").unwrap_or_else(|_| format!("0.0.0.0:{}", var("PORT", "8080")));
    let port = bind.rsplit(':').next().unwrap_or("8080").to_string();
    let probe = async {
        let mut s = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}"))
            .await
            .ok()?;
        s.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n")
            .await
            .ok()?;
        let mut head = [0u8; 12];
        s.read_exact(&mut head).await.ok()?;
        head.ends_with(b" 200").then_some(())
    };
    match tokio::time::timeout(std::time::Duration::from_secs(3), probe).await {
        Ok(Some(())) => 0,
        _ => 1,
    }
}
#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().collect();
    if args.get(1).map(String::as_str) == Some("break-glass") {
        if let Err(e) = break_glass::run(&args[2..]).await {
            eprintln!("break-glass failed: {e:?}");
            std::process::exit(1);
        }
        return;
    }

    if args.get(1).map(String::as_str) == Some("healthcheck") {
        std::process::exit(healthcheck().await);
    }
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let db = db::open(
        &var("ABACUS_DATABASE_URL", "abacus.db"),
        env::var("ABACUS_DATABASE_TOKEN").ok(),
    )
    .await
    .expect("cannot open database");

    // The browser origin of the UI. Passkeys are bound to it (and to ABACUS_RP_ID, a domain suffix of it); CORS allows it.
    let origin = Url::parse(&var("ABACUS_RP_ORIGIN", "http://localhost:5173"))
        .expect("ABACUS_RP_ORIGIN must be a URL");
    let rp_id = env::var("ABACUS_RP_ID")
        .unwrap_or_else(|_| origin.host_str().expect("origin has no host").to_string());
    let webauthn = WebauthnBuilder::new(&rp_id, &origin)
        .expect("invalid ABACUS_RP_ID / ABACUS_RP_ORIGIN")
        .rp_name("abacus")
        .build()
        .expect("cannot build webauthn");

    // Extra browser origins (comma-separated) allowed to call the API, e.g. the docs site, whose "try it" console runs in the browser.
    let mut origins =
        vec![HeaderValue::from_str(&origin.origin().ascii_serialization()).expect("bad origin")];
    for o in var("ABACUS_CORS_ORIGINS", "")
        .split(',')
        .map(str::trim)
        .filter(|o| !o.is_empty())
    {
        origins.push(
            HeaderValue::from_str(o.trim_end_matches('/'))
                .expect("ABACUS_CORS_ORIGINS must be comma-separated origins"),
        );
    }
    let cors = CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers(cors_headers());

    let cache = redis_cache().await;

    // ABACUS_ACCESS_LOG_SUBJECTS: hash (default) stores a sha256 prefix of subject_id, plain stores it as sent, off drops it
    let db = Arc::new(db);
    let access = accesslog::Log::spawn(
        db.clone(),
        accesslog::Subjects::from_env(&var("ABACUS_ACCESS_LOG_SUBJECTS", "hash")),
    );
    let state = AppState {
        db,
        cache,
        access,
        webauthn: Arc::new(webauthn),
        #[cfg(feature = "email")]
        mail: match mail::Mailer::from_env().await {
            Ok(m) => {
                tracing::info!(enabled = m.is_some(), "email");
                m.map(Arc::new)
            }
            Err(e) => {
                tracing::error!(error = %e, "ABACUS_EMAIL_ENABLED is on but email is misconfigured");
                std::process::exit(1);
            }
        },
        session_ttl_hours: var("ABACUS_SESSION_HOURS", "12")
            .parse()
            .expect("ABACUS_SESSION_HOURS must be a number"),
    };
    // PORT is set by Cloud Run and similar hosts; ABACUS_BIND wins when set
    let bind =
        env::var("ABACUS_BIND").unwrap_or_else(|_| format!("0.0.0.0:{}", var("PORT", "8080")));
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .expect("cannot bind");
    tracing::info!(%bind, %rp_id, "abacus listening");
    axum::serve(
        listener,
        api::router(state)
            .layer(cors)
            .into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        tokio::signal::ctrl_c().await.ok();
    })
    .await
    .expect("server error");
}
