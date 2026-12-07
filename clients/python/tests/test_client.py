import asyncio
import json
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer

import pytest

from abacus_flags_client import AbacusError, AsyncClient, Client

calls = []


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        calls.append((self.path, self.headers.get("Authorization"), None, None))
        auth = self.headers.get("Authorization")
        if self.path == "/healthz":
            out, code = b"ok", 200
        elif auth in ("Bearer abc_ok", "Bearer abg_gen"):
            out, code = b'{"status":"ok"}', 200
        else:
            out, code = b'{"error":"key does not exist"}', 401
        self.send_response(code)
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        calls.append((self.path, self.headers["Authorization"], self.headers.get("X-Client-Name"), body))
        if self.path == "/v1/access-tokens":
            out, code = {"token": "aba_1", "expires_in": 3600}, 200
        elif self.headers["Authorization"] == "Bearer aba_1" or self.headers["Authorization"] == "Bearer abc_ok":
            if body["flag"] == "missing":
                out, code = {"error": "flag not found"}, 404
            else:
                out, code = {"flag": body["flag"], "namespace": "default", "environment": body["environment"],
                             "variant": "true", "value": True, "reason": "static", "version": 2, "rule": None,
                             "event_id": None}, 200
        else:
            out, code = {"error": "missing or invalid API key"}, 401
        data = json.dumps(out).encode()
        self.send_response(code)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


@pytest.fixture(scope="module")
def url():
    srv = HTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    yield f"http://127.0.0.1:{srv.server_port}/"
    srv.shutdown()


def test_evaluate_sends_only_set_fields(url):
    calls.clear()
    r = Client(url, "abc_ok", environment="prod", client_name="web").evaluate("banner", subject_id="u1")
    assert (r.value, r.reason, r.version) == (True, "static", 2)
    assert calls[0] == ("/v1/evaluate", "Bearer abc_ok", "web", {"flag": "banner", "environment": "prod", "subject_id": "u1"})


def test_error_status_and_message(url):
    with pytest.raises(AbacusError) as e:
        Client(url, "abc_ok", environment="prod").evaluate("missing")
    assert (e.value.status, e.value.message) == (404, "flag not found")
    with pytest.raises(AbacusError) as e:
        Client(url, "abc_bad").evaluate("x")
    assert e.value.status == 401


def test_generator_mints_once_and_reuses(url):
    calls.clear()
    c = Client(url, "abg_gen", environment="prod")
    c.evaluate("a")
    c.evaluate("b")
    assert [p for p, *_ in calls] == ["/v1/access-tokens", "/v1/evaluate", "/v1/evaluate"]
    assert calls[0][1] == "Bearer abg_gen" and calls[1][1] == "Bearer aba_1"


def test_ping_needs_no_key_and_authenticated_ping_checks_it(url):
    calls.clear()
    c = Client(url, "abc_ok")
    c.ping()
    c.authenticated_ping()
    assert calls == [("/healthz", None, None, None), ("/v1/ping", "Bearer abc_ok", None, None)]
    Client(url, "abg_gen").authenticated_ping()
    assert calls[-1][1] == "Bearer abg_gen"  # tests the generator itself, mints nothing
    with pytest.raises(AbacusError) as e:
        Client(url, "abc_gone").authenticated_ping()
    assert (e.value.status, e.value.message) == (401, "key does not exist")


def test_ping_unreachable():
    with pytest.raises(AbacusError) as e:
        Client("http://127.0.0.1:1", "abc_ok", timeout=1).ping()
    assert e.value.status == 0


def test_unknown_option_is_rejected(url):
    with pytest.raises(TypeError):
        Client(url, "abc_ok").evaluate("x", subjectid="typo")


def test_async_client_has_the_same_behaviour(url):
    async def go():
        calls.clear()
        async with AsyncClient(url, "abc_ok", environment="prod", client_name="web") as c:
            r = await c.evaluate("banner", subject_id="u1", plan="pro")
            assert (r.value, r.reason) == (True, "static")
            assert calls[0] == ("/v1/evaluate", "Bearer abc_ok", "web",
                                {"flag": "banner", "environment": "prod", "subject_id": "u1", "plan": "pro"})
            with pytest.raises(AbacusError) as e:
                await c.evaluate("missing")
            assert (e.value.status, e.value.message) == (404, "flag not found")
            await c.ping()
            await c.authenticated_ping()
        async with AsyncClient(url, "abc_gone") as c:
            with pytest.raises(AbacusError) as e:
                await c.authenticated_ping()
            assert (e.value.status, e.value.message) == (401, "key does not exist")
        calls.clear()
        async with AsyncClient(url, "abg_gen", environment="prod") as c:
            await asyncio.gather(c.evaluate("a"), c.evaluate("b"))
            await c.evaluate("c")
        assert [p for p, *_ in calls].count("/v1/access-tokens") == 1
        async with AsyncClient("http://127.0.0.1:1", "abc_ok", timeout=1) as c:
            with pytest.raises(AbacusError) as e:
                await c.ping()
            assert e.value.status == 0

    asyncio.run(go())


def test_logging_levels_and_no_secrets(url, caplog):
    import logging

    caplog.set_level(logging.DEBUG, logger="abacus_flags_client")
    c = Client(url, "abg_gen", environment="prod")
    c.evaluate("banner", subject_id="user-secret-42")
    with pytest.raises(AbacusError):
        c.evaluate("missing")  # 404: debug only
    with pytest.raises(AbacusError):
        Client(url, "abc_gone").authenticated_ping()  # 401: warning
    with pytest.raises(AbacusError):
        Client("http://127.0.0.1:1", "abc_ok", timeout=1).ping()  # unreachable: warning
    by = {lvl: [r.getMessage() for r in caplog.records if r.levelno == lvl] for lvl in (10, 20, 30)}
    assert any(m.startswith("minted access key") for m in by[20])
    assert any("evaluated flag=banner" in m and "reason=static" in m for m in by[10])
    assert any("/v1/evaluate -> 404" in m for m in by[10])
    assert any("/v1/ping -> 401" in m for m in by[30])
    assert any("/healthz failed" in m for m in by[30])
    text = caplog.text
    for secret in ("abg_gen", "aba_1", "abc_gone", "abc_ok", "user-secret-42"):
        assert secret not in text
def test_client_defaults_per_call_wins_and_environment_not_overridable(url):
    calls.clear()
    c = Client(url, "abc_ok", environment="prod", country="US", plan="free")
    c.evaluate("banner", plan="pro", namespace="ns")
    assert calls[0][3] == {"flag": "banner", "namespace": "ns", "environment": "prod", "country": "US", "plan": "pro"}
    with pytest.raises(TypeError):
        c.evaluate("banner", environment="dev")
