package abacusflags

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"reflect"
	"strings"
	"testing"
)

type call struct {
	path, auth, client string
	body               map[string]any
}

func fake(calls *[]call) *httptest.Server {
	return httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		var b map[string]any
		_ = json.NewDecoder(r.Body).Decode(&b)
		*calls = append(*calls, call{r.URL.Path, r.Header.Get("Authorization"), r.Header.Get("X-Client-Name"), b})
		switch {
		case r.URL.Path == "/healthz":
			_, _ = w.Write([]byte("ok"))
		case r.URL.Path == "/v1/ping" && (r.Header.Get("Authorization") == "Bearer abc_ok" || r.Header.Get("Authorization") == "Bearer abg_gen"):
			_, _ = w.Write([]byte(`{"status":"ok"}`))
		case r.URL.Path == "/v1/ping":
			w.WriteHeader(401)
			_, _ = w.Write([]byte(`{"error":"key does not exist"}`))
		case r.URL.Path == "/v1/access-tokens":
			_, _ = w.Write([]byte(`{"token":"aba_1","expires_in":3600}`))
		case r.Header.Get("Authorization") == "Bearer abc_bad":
			w.WriteHeader(401)
			_, _ = w.Write([]byte(`{"error":"missing or invalid API key"}`))
		case b["flag"] == "missing":
			w.WriteHeader(404)
			_, _ = w.Write([]byte(`{"error":"flag not found"}`))
		default:
			_, _ = w.Write([]byte(`{"flag":"banner","namespace":"default","environment":"prod","variant":"true","value":true,"reason":"static","version":2,"rule":null,"event_id":null}`))
		}
	}))
}

func TestEvaluateSendsOnlySetFields(t *testing.T) {
	var calls []call
	s := fake(&calls)
	defer s.Close()
	c, _ := New(Options{BaseURL: s.URL + "/", APIKey: "abc_ok", Environment: "prod", ClientName: "web"})
	e, err := c.Evaluate(context.Background(), "banner", EvaluateOptions{SubjectID: "u1"})
	if err != nil {
		t.Fatal(err)
	}
	if b, _ := e.Bool(); !b || e.Reason != "static" || e.Version != 2 {
		t.Fatalf("bad evaluation %+v", e)
	}
	want := call{"/v1/evaluate", "Bearer abc_ok", "web", map[string]any{"flag": "banner", "environment": "prod", "subject_id": "u1"}}
	if !reflect.DeepEqual(calls[0], want) {
		t.Fatalf("got %+v want %+v", calls[0], want)
	}
}

func TestErrorStatusAndMessage(t *testing.T) {
	var calls []call
	s := fake(&calls)
	defer s.Close()
	c, _ := New(Options{BaseURL: s.URL, APIKey: "abc_ok"})
	_, err := c.Evaluate(context.Background(), "missing", EvaluateOptions{})
	var e *Error
	if !errors.As(err, &e) || e.Status != 404 || e.Message != "flag not found" {
		t.Fatalf("got %v", err)
	}
	c, _ = New(Options{BaseURL: s.URL, APIKey: "abc_bad"})
	if _, err = c.Evaluate(context.Background(), "x", EvaluateOptions{}); !errors.As(err, &e) || e.Status != 401 {
		t.Fatalf("got %v", err)
	}
}

func TestGeneratorMintsOnceAndReuses(t *testing.T) {
	var calls []call
	s := fake(&calls)
	defer s.Close()
	c, _ := New(Options{BaseURL: s.URL, APIKey: "abg_gen", Environment: "prod"})
	for i := 0; i < 2; i++ {
		if _, err := c.Evaluate(context.Background(), "a", EvaluateOptions{}); err != nil {
			t.Fatal(err)
		}
	}
	if len(calls) != 3 || calls[0].path != "/v1/access-tokens" || calls[0].auth != "Bearer abg_gen" || calls[1].auth != "Bearer aba_1" {
		t.Fatalf("got %+v", calls)
	}
}

func TestPing(t *testing.T) {
	var calls []call
	s := fake(&calls)
	defer s.Close()
	ctx := context.Background()
	c, _ := New(Options{BaseURL: s.URL, APIKey: "abc_ok"})
	if err := c.Ping(ctx); err != nil {
		t.Fatal(err)
	}
	if err := c.AuthenticatedPing(ctx); err != nil {
		t.Fatal(err)
	}
	if calls[0].path != "/healthz" || calls[0].auth != "" || calls[1].path != "/v1/ping" || calls[1].auth != "Bearer abc_ok" {
		t.Fatalf("got %+v", calls)
	}
	g, _ := New(Options{BaseURL: s.URL, APIKey: "abg_gen"})
	if err := g.AuthenticatedPing(ctx); err != nil || len(calls) != 3 {
		t.Fatalf("generator must be tested directly, not minted: %v %+v", err, calls)
	}
	gone, _ := New(Options{BaseURL: s.URL, APIKey: "abc_gone"})
	var e *Error
	if err := gone.AuthenticatedPing(ctx); !errors.As(err, &e) || e.Status != 401 || e.Message != "key does not exist" {
		t.Fatalf("got %v", err)
	}
	down, _ := New(Options{BaseURL: "http://127.0.0.1:1", APIKey: "abc_ok"})
	if err := down.Ping(ctx); !errors.As(err, &e) || e.Status != 0 {
		t.Fatalf("got %v", err)
	}
}

func TestLoggingLevelsAndNoSecrets(t *testing.T) {
	var calls []call
	s := fake(&calls)
	defer s.Close()
	var buf bytes.Buffer
	lg := slog.New(slog.NewTextHandler(&buf, &slog.HandlerOptions{Level: slog.LevelDebug}))
	ctx := context.Background()
	g, _ := New(Options{BaseURL: s.URL, APIKey: "abg_gen", Environment: "prod", Logger: lg})
	_, _ = g.Evaluate(ctx, "banner", EvaluateOptions{SubjectID: "user-secret-42"})
	_, _ = g.Evaluate(ctx, "missing", EvaluateOptions{}) // 404: debug only
	gone, _ := New(Options{BaseURL: s.URL, APIKey: "abc_gone", Logger: lg})
	_ = gone.AuthenticatedPing(ctx) // 401: warn
	down, _ := New(Options{BaseURL: "http://127.0.0.1:1", APIKey: "abc_ok", Logger: lg})
	_ = down.Ping(ctx) // unreachable: warn
	out := buf.String()
	has := func(level, needle string) bool {
		for _, l := range strings.Split(out, "\n") {
			if strings.Contains(l, "level="+level) && strings.Contains(l, needle) {
				return true
			}
		}
		return false
	}
	if !has("INFO", "minted access key") || !has("DEBUG", "flag=banner") || !has("DEBUG", "status=404") ||
		!has("WARN", "path=/v1/ping") || !has("WARN", "status=401") || !has("WARN", "request failed") {
		t.Fatalf("missing log lines:\n%s", out)
	}
	for _, secret := range []string{"abg_gen", "aba_1", "abc_gone", "abc_ok", "user-secret-42"} {
		if strings.Contains(out, secret) {
			t.Fatalf("%s leaked:\n%s", secret, out)
		}
	}
	// the default logger is silent and does not panic
	quiet, _ := New(Options{BaseURL: s.URL, APIKey: "abc_ok"})
	if err := quiet.Ping(ctx); err != nil {
		t.Fatal(err)
	}
}
func TestClientDefaultsPerCallWins(t *testing.T) {
	var calls []call
	s := fake(&calls)
	defer s.Close()
	c, _ := New(Options{BaseURL: s.URL, APIKey: "abc_ok", Environment: "prod", Country: "US", Plan: "free"})
	if _, err := c.Evaluate(context.Background(), "banner", EvaluateOptions{Plan: "pro", Namespace: "ns"}); err != nil {
		t.Fatal(err)
	}
	want := map[string]any{"flag": "banner", "namespace": "ns", "environment": "prod", "country": "US", "plan": "pro"}
	if !reflect.DeepEqual(calls[0].body, want) {
		t.Fatalf("got %+v want %+v", calls[0].body, want)
	}
}
