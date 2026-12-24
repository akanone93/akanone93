// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package provider_test

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ai/provider"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// credential is what must never be seen in an error.
const credential = "test-credential" //nolint:gosec // G101: a made-up value the tests look for.

// sse writes an answer as a stream of the given pieces.
func sse(w http.ResponseWriter, finish string, pieces ...string) {
	w.Header().Set("Content-Type", "text/event-stream; charset=utf-8")
	_, _ = io.WriteString(w, ": a comment\n\nevent: message\n")
	for _, p := range pieces {
		data, _ := json.Marshal(p)
		_, _ = fmt.Fprintf(w, "data: {\"choices\":[{\"delta\":{\"content\":%s}}]}\n\n", data)
	}
	_, _ = fmt.Fprintf(w, "data: {\"choices\":[{\"delta\":{},\"finish_reason\":%q}]}\n\n", finish)
	_, _ = io.WriteString(w, `data: {"choices":[],"usage":{"prompt_tokens":100,"completion_tokens":20,"prompt_tokens_details":{"cached_tokens":64}}}`+"\n\n")
	_, _ = io.WriteString(w, "data: [DONE]\n\n")
}

// newClient returns a client for a handler. It never really pauses.
func newClient(t *testing.T, handler http.HandlerFunc) (*provider.Client, *[]time.Duration) {
	t.Helper()
	srv := httptest.NewServer(handler)
	t.Cleanup(srv.Close)
	var pauses []time.Duration
	return provider.New(provider.Config{
		BaseURL: srv.URL + "/v1/", Credential: credential, Transport: srv.Client().Transport,
		ResponseBytes: 64 << 10, IdleTimeout: 5 * time.Second,
		Wait: func(_ context.Context, d time.Duration) error { pauses = append(pauses, d); return nil },
	}), &pauses
}

// ask sends one message.
func ask(c *provider.Client, onText func(string)) (provider.Response, error) {
	return c.Complete(context.Background(), provider.Request{
		Model: "m", MaxTokens: 50, Messages: []provider.Message{{Role: provider.RoleUser, Text: "secret prompt"}},
	}, onText)
}

// Verifies: AI-001, AI-006.
func TestCompleteStreamsTheAnswer_AI_001(t *testing.T) {
	t.Parallel()
	c, _ := newClient(t, func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/v1/chat/completions" || r.Method != http.MethodPost {
			t.Errorf("%s %s", r.Method, r.URL.Path)
		}
		if got := r.Header.Get("Authorization"); got != "Bearer "+credential {
			t.Errorf("Authorization = %q", got)
		}
		sse(w, "stop", `{"kind"`, `:"final"}`)
	})
	var pieces []string
	out, err := ask(c, func(s string) { pieces = append(pieces, s) })
	if err != nil {
		t.Fatal(err)
	}
	if out.Text != `{"kind":"final"}` || strings.Join(pieces, "|") != `{"kind"|:"final"}` || out.Truncated {
		t.Errorf("got %+v in %q", out, pieces)
	}
	if want := (provider.Usage{InputTokens: 100, OutputTokens: 20, CachedTokens: 64}); out.Usage != want {
		t.Errorf("usage = %+v", out.Usage)
	}
}

// Verifies: AI-001.
func TestCompleteReadsAWholeAnswer_AI_001(t *testing.T) {
	t.Parallel()
	c, _ := newClient(t, func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"hello"},"finish_reason":"length"}]}`)
	})
	out, err := ask(c, nil)
	if err != nil || out.Text != "hello" || !out.Truncated {
		t.Errorf("got %+v, %v", out, err)
	}
	if !out.Usage.Estimated || out.Usage.InputTokens == 0 || out.Usage.OutputTokens == 0 {
		t.Errorf("usage nobody reported must be estimated: %+v", out.Usage)
	}
}

// Verifies: AI-002.
func TestRequestsAreSpelledLikeTheProfile_AI_002(t *testing.T) {
	t.Parallel()
	schema := json.RawMessage(`{"type":"object"}`)
	image := provider.Image{MediaType: "image/png", Data: []byte("x")}
	tests := []struct {
		name string
		req  provider.Request
		want []string
		not  []string
	}{
		{
			"strict",
			provider.Request{Format: provider.FormatStrict, Schema: schema, MaxTokens: 7},
			[]string{`"type":"json_schema"`, `"strict":true`, `"schema":{"type":"object"}`, `"max_tokens":7`, `"include_usage":true`, `"stream":true`},
			[]string{"max_completion_tokens"},
		},
		{"schema", provider.Request{Format: provider.FormatSchema, Schema: schema}, []string{`"strict":false`}, []string{"max_tokens"}},
		{"json", provider.Request{Format: provider.FormatJSON, Schema: schema}, []string{`"response_format":{"type":"json_object"}`}, []string{"json_schema"}},
		{"text", provider.Request{Format: provider.FormatText}, nil, []string{"response_format"}},
		{
			"other spelling",
			provider.Request{MaxTokens: 7, Profile: provider.Profile{CompletionTokens: true, NoStreamUsage: true}},
			[]string{`"max_completion_tokens":7`},
			[]string{"stream_options", `"max_tokens"`},
		},
		{
			"image",
			provider.Request{Messages: []provider.Message{{Role: provider.RoleUser, Text: "look", Images: []provider.Image{image}}}},
			[]string{`{"type":"text","text":"look"}`, `{"type":"image_url","image_url":{"url":"data:image/png;base64,eA=="}}`},
			nil,
		},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			var body string
			c, _ := newClient(t, func(w http.ResponseWriter, r *http.Request) {
				data, _ := io.ReadAll(r.Body)
				body = string(data)
				sse(w, "stop", "ok")
			})
			if _, err := c.Complete(context.Background(), tt.req, nil); err != nil {
				t.Fatal(err)
			}
			for _, want := range tt.want {
				if !strings.Contains(body, want) {
					t.Errorf("%s is missing in %s", want, body)
				}
			}
			for _, not := range tt.not {
				if strings.Contains(body, not) {
					t.Errorf("%s must not be in %s", not, body)
				}
			}
		})
	}
}

// fail answers with an error status.
func fail(status int, body string) http.HandlerFunc {
	return func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(status)
		_, _ = io.WriteString(w, body)
	}
}

// Verifies: AI-001, AI-040.
//
// Every failure has its code, and none repeats the credential, the prompt or
// the provider's text.
func TestFailuresAreNamedAndSayNothingSecret_AI_040(t *testing.T) {
	t.Parallel()
	leak := `"message":"bad key ` + credential + ` in secret prompt"`
	tests := []struct {
		name    string
		handler http.HandlerFunc
		code    plxerr.Code
		calls   int
		says    string
	}{
		{"unauthorised", fail(401, `{"error":{`+leak+`,"code":"invalid_api_key"}}`), plxerr.AICredentialRefused, 1, "status 401, invalid_api_key"},
		{"forbidden", fail(403, `nonsense`), plxerr.AICredentialRefused, 1, "status 403)"},
		{"limited", fail(429, `{"error":{`+leak+`,"type":"rate_limit_error"}}`), plxerr.AIProviderRateLimited, 3, "rate_limit_error"},
		{"no money left", fail(429, `{"error":{"code":"insufficient_quota"}}`), plxerr.AIProviderRateLimited, 1, "insufficient_quota"},
		{"too large", fail(413, ``), plxerr.AIContextTooLarge, 1, "larger"},
		{"context", fail(400, `{"error":{`+leak+`,"code":"context_length_exceeded"}}`), plxerr.AIContextTooLarge, 1, "larger"},
		{"broken", fail(503, `<html>`+credential), plxerr.AIProviderUnreachable, 3, "status 503"},
		{"refused", fail(400, `{"error":{`+leak+`,"code":"Not A Word: secret prompt"}}`), plxerr.AIProviderAnswerInvalid, 1, "status 400)"},
		{"redirect", func(w http.ResponseWriter, r *http.Request) {
			http.Redirect(w, r, "https://elsewhere.example/", http.StatusTemporaryRedirect)
		}, plxerr.AIProviderAnswerInvalid, 1, "status 307"},
		{"not the format", func(w http.ResponseWriter, _ *http.Request) { _, _ = io.WriteString(w, "secret prompt") }, plxerr.AIProviderAnswerInvalid, 1, "expected format"},
		{"empty", func(w http.ResponseWriter, _ *http.Request) { sse(w, "stop") }, plxerr.AIProviderAnswerInvalid, 3, "empty answer"},
		{"filtered", func(w http.ResponseWriter, _ *http.Request) { sse(w, "content_filter", "a") }, plxerr.AIProviderAnswerInvalid, 1, "content filter"},
		{"too long", func(w http.ResponseWriter, _ *http.Request) { sse(w, "stop", strings.Repeat("x", 70<<10)) }, plxerr.AIProviderAnswerInvalid, 1, "larger than allowed"},
		{"error in the stream", func(w http.ResponseWriter, _ *http.Request) {
			w.Header().Set("Content-Type", "text/event-stream")
			_, _ = io.WriteString(w, `data: {"error":{`+leak+`,"code":"overloaded"}}`+"\n\n")
		}, plxerr.AIProviderUnreachable, 3, "overloaded"},
		{"ends early", func(w http.ResponseWriter, _ *http.Request) {
			w.Header().Set("Content-Type", "text/event-stream")
			_, _ = io.WriteString(w, `data: {"choices":[{"delta":{"content":"half"}}]}`+"\n\n")
		}, plxerr.AIProviderUnreachable, 1, "ended the answer early"},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			calls := 0
			c, _ := newClient(t, func(w http.ResponseWriter, r *http.Request) { calls++; tt.handler(w, r) })
			_, err := ask(c, nil)
			if code, _ := plxerr.CodeOf(err); code != tt.code || !strings.Contains(err.Error(), tt.says) {
				t.Errorf("got %v, want %s with %q", err, tt.code, tt.says)
			}
			for _, secret := range []string{credential, "secret prompt"} {
				if err != nil && strings.Contains(err.Error(), secret) {
					t.Errorf("the error repeats %q: %v", secret, err)
				}
			}
			if calls != tt.calls {
				t.Errorf("%d calls, want %d", calls, tt.calls)
			}
		})
	}
}

// Verifies: AI-001.
func TestAPassingFailureIsRepeated_AI_001(t *testing.T) {
	t.Parallel()
	calls := 0
	c, pauses := newClient(t, func(w http.ResponseWriter, r *http.Request) {
		calls++
		if calls < 3 {
			w.Header().Set("Retry-After", "4")
			fail(429, `{}`)(w, r)
			return
		}
		sse(w, "stop", "ok")
	})
	out, err := ask(c, nil)
	if err != nil || out.Text != "ok" || fmt.Sprint(*pauses) != "[4s 4s]" {
		t.Errorf("got %+v, %v after %v", out, err, *pauses)
	}
}

// Verifies: AI-001.
func TestALongWaitIsLeftToTheCaller_AI_001(t *testing.T) {
	t.Parallel()
	c, pauses := newClient(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Retry-After", "3600")
		fail(429, `{}`)(w, r)
	})
	if _, err := ask(c, nil); err == nil || len(*pauses) != 0 {
		t.Errorf("got %v after %v", err, *pauses)
	}
}

// Verifies: AI-001.
func TestASilentProviderIsGivenUp_AI_001(t *testing.T) {
	t.Parallel()
	done := make(chan struct{})
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/event-stream")
		_, _ = io.WriteString(w, `data: {"choices":[{"delta":{"content":"half"}}]}`+"\n\n")
		w.(http.Flusher).Flush()
		select {
		case <-r.Context().Done():
		case <-done:
		}
	}))
	defer srv.Close()
	defer close(done)
	c := provider.New(provider.Config{BaseURL: srv.URL, Transport: srv.Client().Transport, ResponseBytes: 1 << 10, IdleTimeout: 50 * time.Millisecond})
	_, err := ask(c, nil)
	if code, _ := plxerr.CodeOf(err); code != plxerr.AIProviderUnreachable || !strings.Contains(err.Error(), "in time") {
		t.Errorf("got %v", err)
	}
}

// Verifies: AI-001.
func TestCancellingEndsTheCall_AI_001(t *testing.T) {
	t.Parallel()
	c, _ := newClient(t, func(w http.ResponseWriter, _ *http.Request) { sse(w, "stop", "a", "b") })
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	_, err := c.Complete(ctx, provider.Request{Model: "m"}, nil)
	if !errors.Is(err, context.Canceled) {
		t.Errorf("got %v", err)
	}
}

// Verifies: AI-001.
func TestAnUnreachableProviderIsNamed_AI_001(t *testing.T) {
	t.Parallel()
	for _, base := range []string{"http://127.0.0.1:1", "::not a url"} {
		c := provider.New(provider.Config{
			BaseURL: base, Transport: http.DefaultTransport, ResponseBytes: 1 << 10, IdleTimeout: time.Second,
			Wait: func(context.Context, time.Duration) error { return nil },
		})
		if _, err := ask(c, nil); err == nil {
			t.Errorf("%s answered", base)
		} else if code, _ := plxerr.CodeOf(err); code != plxerr.AIProviderUnreachable {
			t.Errorf("%s: %v", base, err)
		}
	}
}

// model is a fake model with abilities.
type model struct {
	formats          []string // the response formats the server takes
	completionTokens bool
	noStreamUsage    bool
	images           bool
	jsonOnlyIfAsked  bool
}

// ServeHTTP answers like a server with that model.
func (m model) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	data, _ := io.ReadAll(r.Body)
	has := func(s string) bool { return bytes.Contains(data, []byte(s)) }
	format := "text"
	switch {
	case has(`"strict":true`):
		format = "strict"
	case has(`"json_schema"`):
		format = "schema"
	case has(`"json_object"`):
		format = "json"
	}
	taken := format == "text"
	for _, f := range m.formats {
		taken = taken || f == format
	}
	switch {
	case !taken, m.completionTokens && has(`"max_tokens"`), m.noStreamUsage && has("stream_options"):
		fail(400, `{"error":{"code":"unsupported_parameter"}}`)(w, r)
	case has("image_url") && !m.images:
		fail(500, `{}`)(w, r)
	case has("image_url"):
		sse(w, "stop", "Red.")
	case has("the word yes"):
		sse(w, "stop", "yes")
	case format == "text" && m.jsonOnlyIfAsked:
		sse(w, "stop", "<think>a text widget</think>Sure:\n```json\n{\"kind\":\"need\",\"items\":[\"Text\"]}\n```")
	case format == "text":
		sse(w, "stop", "I cannot do that.")
	default:
		sse(w, "stop", `{"kind":"need","items":["Text"]}`)
	}
}

// Verifies: AI-001, AI-002.
func TestProbeMeasuresAModel_AI_002(t *testing.T) {
	t.Parallel()
	tests := []struct {
		name  string
		model model
		want  provider.Profile
	}{
		{"strict", model{formats: []string{"strict", "schema", "json"}, images: true}, provider.Profile{Format: provider.FormatStrict, Images: true, Reports: true}},
		{"schema", model{formats: []string{"schema"}}, provider.Profile{Format: provider.FormatSchema, Reports: true}},
		{"json", model{formats: []string{"json"}, completionTokens: true}, provider.Profile{Format: provider.FormatJSON, CompletionTokens: true, Reports: true}},
		{"text", model{jsonOnlyIfAsked: true, noStreamUsage: true}, provider.Profile{Format: provider.FormatText, NoStreamUsage: true, Reports: true}},
		{"both spellings", model{formats: []string{"json"}, completionTokens: true, noStreamUsage: true}, provider.Profile{Format: provider.FormatJSON, CompletionTokens: true, NoStreamUsage: true, Reports: true}},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			c, _ := newClient(t, tt.model.ServeHTTP)
			got, err := provider.Probe(context.Background(), c, "m", json.RawMessage(`{}`))
			if err != nil || got != tt.want {
				t.Errorf("got %+v, %v\nwant %+v", got, err, tt.want)
			}
		})
	}
}

// Verifies: AI-001, AI-002.
func TestProbeRefusesAModelNobodyCanUse_AI_002(t *testing.T) {
	t.Parallel()
	tests := []struct {
		name    string
		handler http.HandlerFunc
		code    plxerr.Code
	}{
		{"no JSON", model{}.ServeHTTP, plxerr.AIModelAbilityMissing},
		{"wrong credential", fail(401, `{}`), plxerr.AICredentialRefused},
		{"not this API", fail(404, `{}`), plxerr.AIProviderAnswerInvalid},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			c, _ := newClient(t, tt.handler)
			_, err := provider.Probe(context.Background(), c, "m", json.RawMessage(`{}`))
			if code, _ := plxerr.CodeOf(err); code != tt.code {
				t.Errorf("got %v, want %s", err, tt.code)
			}
		})
	}
}
