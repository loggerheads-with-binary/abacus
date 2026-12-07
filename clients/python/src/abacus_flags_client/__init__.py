"""Client-side SDK for abacus. It can evaluate flags and, with a generator key, mint short-lived access keys.

It cannot call admin endpoints or mint any other kind of key. `Client` is synchronous, `AsyncClient` is asyncio.
"""
from __future__ import annotations

import asyncio
import logging
import sys
import threading
import time
from dataclasses import dataclass
from typing import Any, Dict, Optional

import httpx

if sys.version_info >= (3, 12):
    from typing import Literal, TypedDict, Unpack
else:
    from typing_extensions import Literal, TypedDict, Unpack

__all__ = ["Client", "AsyncClient", "Evaluation", "EvaluateOptions", "AbacusError"]

# A library stays silent until the application configures logging. Never logged: keys, tokens, subject ids.
log = logging.getLogger("abacus_flags_client")
log.addHandler(logging.NullHandler())

# Renew a minted access key this long before it expires.
_REFRESH_MARGIN = 30.0


class AbacusError(Exception):
    """The API answered with an error status (`status` is 0 if it could not be reached)."""

    def __init__(self, status: int, message: str):
        super().__init__(f"abacus {status}: {message}")
        self.status = status
        self.message = message


class EvaluateOptions(TypedDict, total=False):
    """Keyword arguments of `evaluate`. Every one is optional; unset ones are not sent."""

    subject_id: str  # hash input for stickiness and rotation; most strategies need it
    attempt: int  # 1-based, required by rotation flags
    country: str  # ISO 3166-1 alpha-2, e.g. "US"
    region: str  # e.g. "US-CA"
    plan: str
    event_id: str  # echoed back and logged by the server
    kind: Literal["boolean", "multivariate"]  # the kind you expect; a mismatch is a 400
    namespace: str  # overrides the client's default


@dataclass(frozen=True)
class Evaluation:
    flag: str
    namespace: str
    environment: str
    variant: str
    value: Any
    reason: str
    version: int
    rule: Optional[int] = None
    event_id: Optional[str] = None


class _Base:
    def __init__(
        self,
        base_url: str,
        api_key: str,
        namespace: Optional[str],
        environment: Optional[str],
        client_name: Optional[str],
        defaults: Dict[str, Optional[str]],
    ):
        if not api_key:
            raise ValueError("api_key is required")
        self._base = base_url.rstrip("/")
        self._key = api_key
        self._namespace = namespace
        self._environment = environment
        self._defaults = defaults  # country, region, plan: per-call values win
        self._headers = {"X-Client-Name": client_name} if client_name else {}
        self._token: Optional[str] = None
        self._token_expires = 0.0

    def _eval_body(self, flag: str, options: Dict[str, Any]) -> Dict[str, Any]:
        unknown = set(options) - set(EvaluateOptions.__annotations__)
        if unknown:
            raise TypeError(f"evaluate() got unexpected options: {', '.join(sorted(unknown))}")
        body: Dict[str, Any] = {"flag": flag, "namespace": self._namespace, "environment": self._environment, **self._defaults}
        body.update(options)
        return {k: v for k, v in body.items() if v is not None}

    def _auth(self, token: Optional[str]) -> Dict[str, str]:
        return {**self._headers, "Authorization": f"Bearer {token}"} if token else dict(self._headers)

    @property
    def _is_generator(self) -> bool:
        return self._key.startswith("abg_")

    def _cached_token(self) -> Optional[str]:
        return self._token if self._token and time.monotonic() < self._token_expires else None

    def _store_token(self, minted: Dict[str, Any]) -> str:
        log.info("minted access key, valid for %ss", minted["expires_in"])
        self._token = minted["token"]
        self._token_expires = time.monotonic() + minted["expires_in"] - _REFRESH_MARGIN
        return self._token

    def _logged(self, method: str, path: str, started: float, resp: Optional[httpx.Response], err: Optional[Exception]):
        ms = round((time.perf_counter() - started) * 1000)
        if resp is None:  # could not reach the server
            log.warning("%s %s failed after %dms: %s", method, path, ms, err or type(err).__name__)
            return
        st = resp.status_code
        # 401/403 mean the key or its address rule is wrong and 5xx the server is unwell: callers that fall back
        # to a default would otherwise hide it. Other 4xx (unknown flag, bad input) are the caller's to handle.
        level = logging.WARNING if st in (401, 403) or st >= 500 else logging.DEBUG
        log.log(level, "%s %s -> %d in %dms", method, path, st, ms)

    def _evaluated(self, e: Evaluation) -> Evaluation:
        log.debug("evaluated flag=%s namespace=%s environment=%s variant=%s reason=%s version=%s",
                  e.flag, e.namespace, e.environment, e.variant, e.reason, e.version)
        return e

    @staticmethod
    def _check(resp: httpx.Response) -> httpx.Response:
        if resp.is_success:
            return resp
        try:
            message = str(resp.json()["error"])
        except (ValueError, KeyError, TypeError):
            message = resp.text  # 400/415/422 from the framework are plain text
        raise AbacusError(resp.status_code, message)

    @staticmethod
    def _evaluation(r: Dict[str, Any]) -> Evaluation:
        return Evaluation(
            flag=r["flag"], namespace=r["namespace"], environment=r["environment"], variant=r["variant"],
            value=r["value"], reason=r["reason"], version=r["version"], rule=r.get("rule"), event_id=r.get("event_id"),
        )


class Client(_Base):
    """Synchronous client. `api_key` is any key that may evaluate (`abk_`, `abc_`, `abu_`, `aba_`).

    A generator key (`abg_`) is also accepted: the client then mints and renews an access key by itself.
    `namespace` and `environment` are optional; the key's defaults apply when both are unset.
    `country`, `region` and `plan` are optional defaults for every evaluation; a per-call value wins.
    Thread-safe. Use it as a context manager, or call `close()`.
    """

    def __init__(
        self,
        base_url: str,
        api_key: str,
        *,
        namespace: Optional[str] = None,
        environment: Optional[str] = None,
        client_name: Optional[str] = None,
        country: Optional[str] = None,
        region: Optional[str] = None,
        plan: Optional[str] = None,
        timeout: float = 10.0,
    ):
        super().__init__(base_url, api_key, namespace, environment, client_name,
                         {"country": country, "region": region, "plan": plan})
        self._http = httpx.Client(timeout=timeout)
        self._lock = threading.Lock()

    def close(self) -> None:
        self._http.close()

    def __enter__(self) -> "Client":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def evaluate(self, flag: str, **options: Unpack[EvaluateOptions]) -> Evaluation:
        body = self._eval_body(flag, dict(options))
        return self._evaluated(self._evaluation(self._send("POST", "/v1/evaluate", self._bearer(), body).json()))

    def ping(self) -> None:
        """Check that the server is reachable and its database answers (`GET /healthz`, no key needed).

        Raises `AbacusError` otherwise (`status` is 0 if it could not be reached).
        """
        self._send("GET", "/healthz", None)

    def authenticated_ping(self) -> None:
        """Check that the configured key is valid (`GET /v1/ping`). Returns nothing on success.

        Raises `AbacusError`: status 401 with "key does not exist" for any key that cannot be used (unknown, revoked,
        expired, deleted, or called from an address it does not allow; the server gives no further detail),
        or status 0 if the server could not be reached. For a generator key this tests the generator itself.
        """
        self._send("GET", "/v1/ping", self._key)

    def mint_access_token(self, ttl_seconds: int = 3600) -> Dict[str, Any]:
        """Exchange a generator key for an `aba_` key: `{"token", "expires_at", "expires_in"}`."""
        return self._send("POST", "/v1/access-tokens", self._key, {"ttl_seconds": ttl_seconds}).json()

    def _bearer(self) -> str:
        if not self._is_generator:
            return self._key
        with self._lock:
            return self._cached_token() or self._store_token(self.mint_access_token())

    def _send(self, method: str, path: str, token: Optional[str], body: Optional[Dict[str, Any]] = None) -> httpx.Response:
        started = time.perf_counter()
        try:
            resp = self._http.request(method, self._base + path, json=body, headers=self._auth(token))
        except httpx.HTTPError as e:
            self._logged(method, path, started, None, e)
            raise AbacusError(0, str(e) or type(e).__name__) from e
        self._logged(method, path, started, resp, None)
        return self._check(resp)


class AsyncClient(_Base):
    """asyncio client with the same methods as `Client`, all coroutines. Use `async with`, or call `await aclose()`."""

    def __init__(
        self,
        base_url: str,
        api_key: str,
        *,
        namespace: Optional[str] = None,
        environment: Optional[str] = None,
        client_name: Optional[str] = None,
        country: Optional[str] = None,
        region: Optional[str] = None,
        plan: Optional[str] = None,
        timeout: float = 10.0,
    ):
        super().__init__(base_url, api_key, namespace, environment, client_name,
                         {"country": country, "region": region, "plan": plan})
        self._http = httpx.AsyncClient(timeout=timeout)
        self._lock: Optional[asyncio.Lock] = None  # created on first use, inside the running loop

    async def aclose(self) -> None:
        await self._http.aclose()

    async def __aenter__(self) -> "AsyncClient":
        return self

    async def __aexit__(self, *exc: object) -> None:
        await self.aclose()

    async def evaluate(self, flag: str, **options: Unpack[EvaluateOptions]) -> Evaluation:
        body = self._eval_body(flag, dict(options))
        return self._evaluated(self._evaluation((await self._send("POST", "/v1/evaluate", await self._bearer(), body)).json()))

    async def ping(self) -> None:
        """See `Client.ping`."""
        await self._send("GET", "/healthz", None)

    async def authenticated_ping(self) -> None:
        """See `Client.authenticated_ping`."""
        await self._send("GET", "/v1/ping", self._key)

    async def mint_access_token(self, ttl_seconds: int = 3600) -> Dict[str, Any]:
        """See `Client.mint_access_token`."""
        return (await self._send("POST", "/v1/access-tokens", self._key, {"ttl_seconds": ttl_seconds})).json()

    async def _bearer(self) -> str:
        if not self._is_generator:
            return self._key
        if self._lock is None:
            self._lock = asyncio.Lock()
        async with self._lock:
            return self._cached_token() or self._store_token(await self.mint_access_token())

    async def _send(
        self, method: str, path: str, token: Optional[str], body: Optional[Dict[str, Any]] = None
    ) -> httpx.Response:
        started = time.perf_counter()
        try:
            resp = await self._http.request(method, self._base + path, json=body, headers=self._auth(token))
        except httpx.HTTPError as e:
            self._logged(method, path, started, None, e)
            raise AbacusError(0, str(e) or type(e).__name__) from e
        self._logged(method, path, started, resp, None)
        return self._check(resp)
