# abacus-flags-client (Rust)

Client-side SDK for [abacus](https://github.com/loggerheads-with-binary/abacus), the feature flag and A/B testing service. It evaluates flags. It has no admin calls and cannot create keys. Built on [reqwest](https://docs.rs/reqwest) with rustls, with an async `Client` and a synchronous `blocking::Client`.

```sh
cargo add abacus-flags-client
```

The `blocking` feature (on by default) provides the synchronous client. For async only: `abacus-flags-client = { version = "...", default-features = false }`.

## Quick start

```rust
use abacus_flags_client::{Client, EvaluateOptions};

let abacus = Client::builder("https://abacus.example.com", std::env::var("ABACUS_KEY")?)
    .environment("prod")
    .client_name("checkout")
    .build()?;

let options = EvaluateOptions::default()
    .set_subject_id("user-42")
    .set_region("US-CA")
    .set_plan("pro");
let r = abacus.evaluate("new-checkout", &options).await?;
if r.value == serde_json::json!(true) { /* … */ }
```

Without an async runtime:

```rust
let abacus = Client::builder(url, key).environment("prod").build_blocking()?; // abacus_flags_client::blocking::Client
let r = abacus.evaluate("new-checkout", &options)?;
```

Do not call the blocking client from a thread that runs an async executor.

### Options

`EvaluateOptions::default()` starts with every field `None`. Fields are set only through `set_*` methods, which take the plain value (not an `Option`) and convert it with `Into`, so `&str` works for strings. Unset fields are not sent.

| Method | Meaning |
|---|---|
| `set_subject_id` | Hash input for stickiness and rotation. Most strategies need it. |
| `set_attempt` | 1-based attempt counter, required by rotation flags. |
| `set_country` | ISO 3166-1 alpha-2, e.g. `"US"`. |
| `set_region` | e.g. `"US-CA"`. |
| `set_plan` | The subject's plan name. |
| `set_event_id` | Correlation id, echoed back and logged by the server. |
| `set_kind` | `Kind::Boolean` or `Kind::Multivariate`. A mismatch is a 400. |
| `set_namespace` | Overrides the client's namespace for one call. The environment is client-level only. |

The result is an `Evaluation` with `flag`, `namespace`, `environment`, `variant`, `value` (a `serde_json::Value`), `reason`, `version`, `rule` and `event_id`.

## Recommended: wrap evaluation in a closure

Region, plan and subject usually come from the current request or user, not from the place where a flag is checked. Build a closure once per request that takes only the flag name, and pass that around. Call sites then cannot forget the context, and every flag is evaluated for the same subject.

```rust
let options = EvaluateOptions::default()
    .set_subject_id(&user.id)
    .set_country(&user.country)
    .set_plan(&user.plan);
let flag = |name: &'static str| abacus.evaluate(name, &options);

let on = flag("new-checkout").await.map(|r| r.value == serde_json::json!(true)).unwrap_or(false);
```

The closure returns the future. Its parameter is `&'static str` (flag names are normally literals) because a closure cannot return a future that borrows a shorter-lived argument. For `blocking::Client` the same closure takes `&str` and returns the `Result` directly. `unwrap_or(false)` is where you decide what a failed lookup means.

## Errors

`Error::Api { status, message }` for an error answer, `Error::Transport` when the server could not be reached, `Error::Config` for an empty URL or key. The SDK picks no fallback value, so choose your own.

## Logging

The crate emits events through the [`tracing`](https://docs.rs/tracing) facade, target `abacus_flags_client`. Install a subscriber to see them, for example with `tracing-subscriber`:

```rust
tracing_subscriber::fmt().with_env_filter("abacus_flags_client=debug").init();
```

| Level | What |
|---|---|
| `DEBUG` | Every request (`method`, `path`, `status`, `ms`) and every evaluation (`flag`, `namespace`, `environment`, `variant`, `reason`, `version`). |
| `INFO` | A generator key minted a new access key. |
| `WARN` | The server could not be reached, answered 5xx, or answered 401 or 403 (bad key or address rule). |

Errors are returned, not also logged, so one failure is not reported twice. API keys, access keys and subject ids are never logged.

## Ping

- `ping()` checks that the server is reachable and healthy. It sends no key.
- `authenticated_ping()` checks that your key is valid.

Both return `Ok(())` or an `Error`. A key that cannot be used (unknown, revoked, expired, deleted, or used from an address it does not allow) always gives `Error::Api { status: 401, message: "key does not exist" }`. The server gives no more detail on purpose.

## Keys

Any key that may evaluate works: `abk_`, `abc_`, `abu_`, `aba_`. With a generator key (`abg_`) the client calls `POST /v1/access-tokens`, caches the short-lived `aba_` key and renews it 30 seconds before it expires. `mint_access_token` returns one directly. Generator keys are the only keys this SDK can exchange. It cannot mint any other kind.

`namespace` and `environment` are optional. When both are unset, the key's defaults apply. `country`, `region` and `plan` can also be set on the client as defaults; a per-call value wins.

## License

MIT
