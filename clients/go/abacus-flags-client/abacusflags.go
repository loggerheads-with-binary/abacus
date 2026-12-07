// Package abacusflags is the client-side SDK for abacus. It evaluates flags and, with a generator key,
// mints short-lived access keys. It cannot call admin endpoints or mint any other kind of key.
package abacusflags

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"strings"
	"sync"
	"time"
)

// refreshMargin is how long before expiry a minted access key is renewed.
const refreshMargin = 30 * time.Second

// Options configures a Client. BaseURL and APIKey are required.
type Options struct {
	BaseURL string
	// APIKey is any key that may evaluate (abk_, abc_, abu_, aba_). A generator key (abg_) makes the client
	// mint and renew an access key by itself.
	APIKey string
	// Namespace and Environment are optional: the key's defaults apply when both are empty.
	Namespace   string
	Environment string
	// ClientName is sent as X-Client-Name and shown in the access log.
	ClientName string
	// Country, Region and Plan are optional defaults for every evaluation; a per-call value wins.
	Country string
	Region  string
	Plan    string
	// Logger receives the SDK's logs. Nil (the default) logs nothing. Levels: Debug for every request and evaluation,
	// Info when a generator key mints an access key, Warn when the server is unreachable, answers 5xx, 401 or 403.
	// Keys, access keys and subject ids are never logged.
	Logger *slog.Logger
	// HTTPClient defaults to a client with a 10 second timeout.
	HTTPClient *http.Client
}

// Client is safe for concurrent use.
type Client struct {
	o    Options
	base string
	http *http.Client

	mu      sync.Mutex
	token   string
	expires time.Time
}

// New returns a Client.
func New(o Options) (*Client, error) {
	if o.BaseURL == "" || o.APIKey == "" {
		return nil, fmt.Errorf("abacusflags: BaseURL and APIKey are required")
	}
	if o.Logger == nil {
		o.Logger = slog.New(discard{})
	}
	h := o.HTTPClient
	if h == nil {
		h = &http.Client{Timeout: 10 * time.Second}
	}
	return &Client{o: o, base: strings.TrimRight(o.BaseURL, "/"), http: h}, nil
}

// discard is the default logger: it drops everything, and reports every level as disabled so no work is done.
type discard struct{}

func (discard) Enabled(context.Context, slog.Level) bool  { return false }
func (discard) Handle(context.Context, slog.Record) error { return nil }
func (d discard) WithAttrs([]slog.Attr) slog.Handler      { return d }
func (d discard) WithGroup(string) slog.Handler           { return d }

// EvaluateOptions are the optional inputs of Evaluate. Zero values are not sent.
type EvaluateOptions struct {
	SubjectID string // hash input for stickiness and rotation
	Attempt   int    // 1-based, required by rotation flags
	Country   string // ISO 3166-1 alpha-2
	Region    string
	Plan      string
	EventID   string
	Kind      string // "boolean" or "multivariate"; a mismatch is a 400
	// Namespace overrides the client's namespace for this call.
	Namespace string
}

// Evaluation is the answer for one flag.
type Evaluation struct {
	Flag        string          `json:"flag"`
	Namespace   string          `json:"namespace"`
	Environment string          `json:"environment"`
	Variant     string          `json:"variant"`
	Value       json.RawMessage `json:"value"` // the variant's JSON value
	Reason      string          `json:"reason"`
	Version     int64           `json:"version"`
	Rule        *int            `json:"rule"`
	EventID     *string         `json:"event_id"`
}

// Bool decodes Value as a boolean.
func (e Evaluation) Bool() (bool, error) { var b bool; return b, json.Unmarshal(e.Value, &b) }

// Decode decodes Value into v.
func (e Evaluation) Decode(v any) error { return json.Unmarshal(e.Value, v) }

// Error is returned for every failed call. Status is 0 if the API could not be reached.
type Error struct {
	Status  int
	Message string
}

func (e *Error) Error() string { return fmt.Sprintf("abacus %d: %s", e.Status, e.Message) }

// Evaluate asks which variant the subject gets for flag.
func (c *Client) Evaluate(ctx context.Context, flag string, opts EvaluateOptions) (*Evaluation, error) {
	pick := func(a, b string) any {
		if a != "" {
			return a
		}
		if b != "" {
			return b
		}
		return nil
	}
	body := map[string]any{"flag": flag}
	for k, v := range map[string]any{
		"namespace":   pick(opts.Namespace, c.o.Namespace),
		"environment": pick("", c.o.Environment),
		"subject_id":  pick(opts.SubjectID, ""),
		"country":     pick(opts.Country, c.o.Country),
		"region":      pick(opts.Region, c.o.Region),
		"plan":        pick(opts.Plan, c.o.Plan),
		"event_id":    pick(opts.EventID, ""),
		"kind":        pick(opts.Kind, ""),
	} {
		if v != nil {
			body[k] = v
		}
	}
	if opts.Attempt != 0 {
		body["attempt"] = opts.Attempt
	}
	token, err := c.bearer(ctx)
	if err != nil {
		return nil, err
	}
	var out Evaluation
	if err := c.post(ctx, "/v1/evaluate", body, token, &out); err != nil {
		return nil, err
	}
	c.o.Logger.LogAttrs(ctx, slog.LevelDebug, "abacus evaluated",
		slog.String("flag", out.Flag), slog.String("namespace", out.Namespace), slog.String("environment", out.Environment),
		slog.String("variant", out.Variant), slog.String("reason", out.Reason), slog.Int64("version", out.Version))
	return &out, nil
}

// Ping checks that the server is reachable and healthy (GET /healthz). No key is sent.
func (c *Client) Ping(ctx context.Context) error {
	return c.do(ctx, http.MethodGet, "/healthz", nil, "", nil)
}

// AuthenticatedPing checks that the configured key is valid (GET /v1/ping). A key that cannot be used (unknown,
// revoked, expired, deleted, or not allowed from this address) always gives *Error{Status: 401, Message: "key does
// not exist"}: the server gives no more detail. Status 0 means the server could not be reached. For a generator
// key this tests the generator itself.
func (c *Client) AuthenticatedPing(ctx context.Context) error {
	return c.do(ctx, http.MethodGet, "/v1/ping", nil, c.o.APIKey, nil)
}

// AccessToken is a short-lived aba_ key.
type AccessToken struct {
	Token     string    `json:"token"`
	ExpiresAt time.Time `json:"expires_at"`
	ExpiresIn int       `json:"expires_in"`
}

// MintAccessToken exchanges a generator key (abg_) for a short-lived access key. ttlSeconds is 60 to 3600.
func (c *Client) MintAccessToken(ctx context.Context, ttlSeconds int) (*AccessToken, error) {
	var out AccessToken
	err := c.post(ctx, "/v1/access-tokens", map[string]any{"ttl_seconds": ttlSeconds}, c.o.APIKey, &out)
	return &out, err
}

func (c *Client) bearer(ctx context.Context) (string, error) {
	if !strings.HasPrefix(c.o.APIKey, "abg_") {
		return c.o.APIKey, nil
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.token == "" || !time.Now().Before(c.expires) {
		t, err := c.MintAccessToken(ctx, 3600)
		if err != nil {
			return "", err
		}
		c.o.Logger.LogAttrs(ctx, slog.LevelInfo, "abacus minted access key", slog.Int("expires_in", t.ExpiresIn))
		c.token, c.expires = t.Token, time.Now().Add(time.Duration(t.ExpiresIn)*time.Second-refreshMargin)
	}
	return c.token, nil
}

func (c *Client) post(ctx context.Context, path string, body any, token string, out any) error {
	return c.do(ctx, http.MethodPost, path, body, token, out)
}

// do sends the request; a nil body sends none, an empty token sends no key, a nil out ignores the answer.
func (c *Client) do(ctx context.Context, method, path string, body any, token string, out any) error {
	var rd io.Reader
	if body != nil {
		raw, _ := json.Marshal(body)
		rd = bytes.NewReader(raw)
	}
	req, err := http.NewRequestWithContext(ctx, method, c.base+path, rd)
	if err != nil {
		return &Error{Message: err.Error()}
	}
	if token != "" {
		req.Header.Set("Authorization", "Bearer "+token)
	}
	if body != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	if c.o.ClientName != "" {
		req.Header.Set("X-Client-Name", c.o.ClientName)
	}
	started := time.Now()
	res, err := c.http.Do(req)
	if err != nil {
		c.o.Logger.LogAttrs(ctx, slog.LevelWarn, "abacus request failed", slog.String("method", method),
			slog.String("path", path), slog.Duration("took", time.Since(started)), slog.String("error", err.Error()))
		return &Error{Message: err.Error()}
	}
	defer res.Body.Close()
	// 401/403 mean the key or its address rule is wrong and 5xx the server is unwell: callers that fall back to a
	// default would otherwise hide it. Other 4xx (unknown flag, bad input) are the caller's to handle.
	level := slog.LevelDebug
	if s := res.StatusCode; s == http.StatusUnauthorized || s == http.StatusForbidden || s >= 500 {
		level = slog.LevelWarn
	}
	c.o.Logger.LogAttrs(ctx, level, "abacus request", slog.String("method", method), slog.String("path", path),
		slog.Int("status", res.StatusCode), slog.Duration("took", time.Since(started)))
	data, err := io.ReadAll(res.Body)
	if err != nil {
		return &Error{Status: res.StatusCode, Message: err.Error()}
	}
	if res.StatusCode != http.StatusOK {
		var e struct {
			Error string `json:"error"`
		}
		msg := strings.TrimSpace(string(data)) // framework errors are plain text
		if json.Unmarshal(data, &e) == nil && e.Error != "" {
			msg = e.Error
		}
		return &Error{Status: res.StatusCode, Message: msg}
	}
	if out == nil {
		return nil
	}
	if err := json.Unmarshal(data, out); err != nil {
		return &Error{Status: res.StatusCode, Message: "bad response: " + err.Error()}
	}
	return nil
}
