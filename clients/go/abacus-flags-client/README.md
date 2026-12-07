# abacus-flags-client (Go)

Client-side SDK for [abacus](https://github.com/loggerheads-with-binary/abacus), the feature flag and A/B testing service. It evaluates flags. It has no admin calls and cannot create keys. It uses only the standard library (`net/http`). Calls block and take a `context.Context`; run them from goroutines as needed. A `Client` is safe for concurrent use.

```sh
go get github.com/loggerheads-with-binary/abacus/clients/go/abacus-flags-client
```

## Quick start

```go
import abacusflags "github.com/loggerheads-with-binary/abacus/clients/go/abacus-flags-client"

c, err := abacusflags.New(abacusflags.Options{
	BaseURL:     "https://abacus.example.com",
	APIKey:      os.Getenv("ABACUS_KEY"),
	Environment: "prod",
	ClientName:  "checkout",
})
if err != nil { /* … */ }

e, err := c.Evaluate(ctx, "new-checkout", abacusflags.EvaluateOptions{SubjectID: "user-42", Country: "US", Plan: "pro"})
if err == nil {
	if on, _ := e.Bool(); on { /* … */ }
}
```

`EvaluateOptions` fields: `SubjectID`, `Attempt`, `Country`, `Region`, `Plan`, `EventID`, `Kind` (`"boolean"` or `"multivariate"`), and `Namespace` to override the client's namespace (the environment is client-level only). Zero values are not sent. The result has `Flag`, `Namespace`, `Environment`, `Variant`, `Value` (raw JSON; use `Bool()` or `Decode(&v)`), `Reason`, `Version`, `Rule` and `EventID`.

## Recommended: wrap evaluation in a closure

Region, plan and subject usually come from the current request or user, not from the place where a flag is checked. Build a function once per request that takes only the flag name, and pass that around. Call sites then cannot forget the context, and every flag is evaluated for the same subject.

```go
func flagsFor(c *abacusflags.Client, u User) func(ctx context.Context, name string) bool {
	opts := abacusflags.EvaluateOptions{SubjectID: u.ID, Country: u.Country, Region: u.Region, Plan: u.Plan}
	return func(ctx context.Context, name string) bool {
		e, err := c.Evaluate(ctx, name, opts)
		if err != nil {
			return false // decide what a failed lookup means for this flag
		}
		on, _ := e.Bool()
		return on
	}
}

flag := flagsFor(c, user)
if flag(ctx, "new-checkout") { /* … */ }
```

## Errors

Failures return `*abacusflags.Error` with `Status` and `Message`. `Status` is 0 when the server could not be reached. The SDK picks no fallback value, so choose your own (see the closure above).

## Logging

The SDK uses `log/slog` (Go 1.21+). It logs nothing unless you set `Options.Logger`:

```go
c, _ := abacusflags.New(abacusflags.Options{BaseURL: url, APIKey: key, Logger: slog.Default()})
```

| Level | What |
|---|---|
| `Debug` | Every request (method, path, status, duration) and every evaluation (flag, namespace, environment, variant, reason, version). |
| `Info` | A generator key minted a new access key. |
| `Warn` | The server could not be reached, answered 5xx, or answered 401 or 403 (bad key or address rule). |

Errors are returned, not also logged, so one failure is not reported twice. API keys, access keys and `SubjectID` are never logged.

## Ping

- `Ping(ctx)` checks that the server is reachable and healthy. It sends no key.
- `AuthenticatedPing(ctx)` checks that your key is valid.

Both return an `error`. A key that cannot be used (unknown, revoked, expired, deleted, or used from an address it does not allow) always gives `Status` 401 and `"key does not exist"`. The server gives no more detail on purpose.

## Keys

Any key that may evaluate works: `abk_`, `abc_`, `abu_`, `aba_`. With a generator key (`abg_`) the client calls `POST /v1/access-tokens`, caches the short-lived `aba_` key and renews it 30 seconds before it expires. `MintAccessToken` returns one directly. Generator keys are the only keys this SDK can exchange. It cannot mint any other kind.

`Namespace` and `Environment` are optional. When both are unset, the key's defaults apply. `Country`, `Region` and `Plan` can also be set on the client as defaults; a per-call value wins.

## License

MIT
