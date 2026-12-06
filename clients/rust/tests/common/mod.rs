use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub type Calls = Arc<Mutex<Vec<(String, String, Value)>>>; // path, authorization, body

/// A one-request-per-connection fake abacus on its own thread, so async and blocking tests can both use it.
pub fn fake() -> (String, Calls) {
    let std_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std_listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", std_listener.local_addr().unwrap());
    let calls: Calls = Default::default();
    let seen = calls.clone();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let l = TcpListener::from_std(std_listener).unwrap();
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let seen = seen.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let (head, body) = loop {
                        let mut chunk = [0u8; 4096];
                        let n = s.read(&mut chunk).await.unwrap();
                        buf.extend_from_slice(&chunk[..n]);
                        let text = String::from_utf8_lossy(&buf).to_string();
                        if let Some(i) = text.find("\r\n\r\n") {
                            let head = text[..i].to_lowercase();
                            let len: usize = head
                                .lines()
                                .find_map(|l| l.strip_prefix("content-length: "))
                                .map_or(0, |n| n.parse().unwrap());
                            if text.len() >= i + 4 + len {
                                break (text[..i].to_string(), text[i + 4..i + 4 + len].to_string());
                            }
                        }
                    };
                    let path = head.split_whitespace().nth(1).unwrap().to_string();
                    let auth = head
                        .lines()
                        .find_map(|l| l.to_lowercase().starts_with("authorization:").then(|| l[15..].to_string()))
                        .unwrap_or_default();
                    let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                    seen.lock().unwrap().push((path.clone(), auth.clone(), body.clone()));
                    let (code, out) = if path == "/healthz" {
                        (200, json!("ok"))
                    } else if path == "/v1/ping" {
                        if auth == "Bearer abc_ok" || auth == "Bearer abg_gen" {
                            (200, json!({"status": "ok"}))
                        } else {
                            (401, json!({"error": "key does not exist"}))
                        }
                    } else if path == "/v1/access-tokens" {
                        (200, json!({"token": "aba_1", "expires_at": "x", "expires_in": 3600}))
                    } else if auth == "Bearer abc_bad" {
                        (401, json!({"error": "missing or invalid API key"}))
                    } else if body["flag"] == "missing" {
                        (404, json!({"error": "flag not found"}))
                    } else {
                        (
                            200,
                            json!({"flag": "banner", "namespace": "default", "environment": "prod", "variant": "true",
                                   "value": true, "reason": "static", "version": 2, "rule": null, "event_id": null}),
                        )
                    };
                    let out = out.to_string();
                    let resp = format!(
                        "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
                        out.len()
                    );
                    s.write_all(resp.as_bytes()).await.unwrap();
                });
            }
        })
    });
    (url, calls)
}
