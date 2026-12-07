# abacus-flags-client (Python)

Client-side SDK for [abacus](https://github.com/loggerheads-with-binary/abacus), the feature flag and A/B testing service. It evaluates flags. It has no admin calls and cannot create keys. Built on [httpx](https://www.python-httpx.org/), with a synchronous `Client` and an asyncio `AsyncClient`. Python 3.9+.

```sh
pip install abacus-flags-client
```

## Quick start

```python
import os
from abacus_flags_client import Client

abacus = Client("https://abacus.example.com", os.environ["ABACUS_KEY"], environment="prod", client_name="checkout")

r = abacus.evaluate("new-checkout", subject_id="user-42", country="US", plan="pro")
if r.value:
    ...
```

`AsyncClient` has the same methods as coroutines:

```python
from abacus_flags_client import AsyncClient

async with AsyncClient("https://abacus.example.com", key, environment="prod") as abacus:
    r = await abacus.evaluate("new-checkout", subject_id="user-42")
```

Both clients keep a connection pool. Use them as context managers (`with` / `async with`), or call `close()` / `await aclose()`. Create one client and reuse it.

### Options

`evaluate(flag, **options)` takes keyword arguments described by the `EvaluateOptions` `TypedDict`, so type checkers and editors complete and check them. All are optional, and unset ones are not sent. A misspelt option raises `TypeError`.

| Option | Meaning |
|---|---|
| `subject_id` | Hash input for stickiness and rotation. Most strategies need it. |
| `attempt` | 1-based attempt counter, required by rotation flags. |
| `country` | ISO 3166-1 alpha-2, e.g. `"US"`. |
| `region` | e.g. `"US-CA"`. |
| `plan` | The subject's plan name. |
| `event_id` | Correlation id, echoed back and logged by the server. |
| `kind` | `"boolean"` or `"multivariate"`. A mismatch is a 400. |
| `namespace` | Overrides the client's namespace for one call. `environment` is client-level only. |

The result is an `Evaluation` with `flag`, `namespace`, `environment`, `variant`, `value`, `reason`, `version`, `rule` and `event_id`.

## Recommended: wrap evaluation in a closure

Region, plan and subject usually come from the current request or user, not from the place where a flag is checked. Build a small function once per request that takes only the flag name and returns its value, and pass that function around. Call sites then cannot forget the context, and every flag is evaluated for the same subject.

```python
from abacus_flags_client import AbacusError

def flags_for(request):
    def flag(name, default=False):
        try:
            return abacus.evaluate(
                name,
                subject_id=request.user.id,
                country=request.geo.country,
                region=request.geo.region,
                plan=request.user.plan,
            ).value
        except AbacusError:
            return default  # decide what a failed lookup means for this flag
    return flag

flag = flags_for(request)
if flag("new-checkout"):
    ...
```

With `AsyncClient`, make the inner function `async def` and `await` the call.

## Errors

Every failure raises `AbacusError` with `.status` and `.message`. `status` is 0 when the server could not be reached. The SDK picks no fallback value, so choose your own (see the closure above).

## Logging

The package logs through the standard `logging` module under the logger name `abacus_flags_client`. It adds only a `NullHandler`, so nothing is printed until your application configures logging.

```python
import logging
logging.getLogger("abacus_flags_client").setLevel(logging.DEBUG)
```

| Level | What |
|---|---|
| `DEBUG` | Every request (method, path, status, milliseconds) and every evaluation (flag, namespace, environment, variant, reason, version). |
| `INFO` | A generator key minted a new access key. |
| `WARNING` | The server could not be reached, answered 5xx, or answered 401 or 403 (bad key or address rule). |

Errors are raised, not also logged at `ERROR`, so one failure is not reported twice. API keys, access keys and `subject_id` are never logged.

## Ping

- `ping()` checks that the server is reachable and healthy. It sends no key.
- `authenticated_ping()` checks that your key is valid.

Both return nothing and raise `AbacusError` on failure. A key that cannot be used (unknown, revoked, expired, deleted, or used from an address it does not allow) always gives `status` 401 and `"key does not exist"`. The server gives no more detail on purpose.

## Keys

Any key that may evaluate works: `abk_` (service), `abc_` (client), `abu_` (user), `aba_` (access).

With a generator key (`abg_`) the client calls `POST /v1/access-tokens` for you, caches the short-lived `aba_` key and renews it 30 seconds before it expires. `mint_access_token(ttl_seconds)` returns one directly. Generator keys are the only keys this SDK can exchange. It cannot mint any other kind.

`namespace` and `environment` are optional. When both are unset, the key's defaults apply. `country`, `region` and `plan` can also be set on the client as defaults; a per-call value wins.

## License

MIT
