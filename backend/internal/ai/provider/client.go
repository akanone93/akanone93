// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package provider

import (
	"bytes"
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Format is how a model is held to JSON.
type Format string

// The formats, from the firmest to the loosest.
const (
	// FormatStrict sends the JSON Schema and asks for strict adherence.
	FormatStrict Format = "strict"
	// FormatSchema sends the JSON Schema without the strict flag.
	FormatSchema Format = "schema"
	// FormatJSON asks for any JSON object; the instructions carry the form.
	FormatJSON Format = "json"
	// FormatText asks for nothing; the instructions alone carry the form.
	FormatText Format = "text"
)

// Role is who wrote a message.
type Role string

// The roles.
const (
	RoleSystem    Role = "system"
	RoleUser      Role = "user"
	RoleAssistant Role = "assistant"
)

// Image is a picture for a model that reads images.
type Image struct {
	// MediaType is image/png, image/jpeg or image/webp.
	MediaType string
	Data      []byte
}

// Message is one turn of a conversation.
type Message struct {
	Role   Role
	Text   string
	Images []Image
}

// Request is one call.
type Request struct {
	Model    string
	Messages []Message
	Format   Format
	// Schema is the JSON Schema of the answer, for the formats that send it.
	Schema json.RawMessage
	// MaxTokens bounds the answer; zero leaves it to the provider.
	MaxTokens int
	// Profile says which spelling of the API the model takes.
	Profile Profile
}

// Usage is what a call consumed, as the provider reports it.
type Usage struct {
	InputTokens, OutputTokens int
	// CachedTokens are the input tokens the provider read from its cache.
	CachedTokens int
	// Estimated is true when the provider reported nothing and the numbers
	// come from the size of the text.
	Estimated bool
}

// Add returns the sum of two usages.
func (u Usage) Add(v Usage) Usage {
	return Usage{
		InputTokens: u.InputTokens + v.InputTokens, OutputTokens: u.OutputTokens + v.OutputTokens,
		CachedTokens: u.CachedTokens + v.CachedTokens, Estimated: u.Estimated || v.Estimated,
	}
}

// Response is a finished answer.
type Response struct {
	Text string
	// Truncated is true when the answer hit the output limit.
	Truncated bool
	Usage     Usage
}

// Config configures a Client.
type Config struct {
	// BaseURL is the API's base, such as https://api.example/v1.
	BaseURL string
	// Credential is sent as a bearer token; empty for a server without one.
	Credential string
	// Transport reaches the provider. In the server it is the egress proxy
	// (ADR-0134). Without one, every call fails: a client never finds a way
	// out by itself.
	Transport http.RoundTripper
	// ResponseBytes bounds one answer as received.
	ResponseBytes int64
	// IdleTimeout ends a call when the provider sends nothing for so long.
	// It covers the wait for the first text, which is long for a slow model.
	IdleTimeout time.Duration
	// Wait pauses between attempts; nil means a real pause.
	Wait func(ctx context.Context, d time.Duration) error
}

// Client calls one provider. It is safe for concurrent use.
type Client struct {
	cfg  Config
	url  string
	http *http.Client
}

// New returns a client.
func New(cfg Config) *Client {
	if cfg.Wait == nil {
		cfg.Wait = pause
	}
	if cfg.Transport == nil {
		cfg.Transport = noTransport{}
	}
	return &Client{
		cfg: cfg,
		url: strings.TrimSuffix(cfg.BaseURL, "/") + "/chat/completions",
		http: &http.Client{
			Transport: cfg.Transport,
			// A redirect would carry the conversation to a host nobody chose.
			CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse },
		},
	}
}

// noTransport takes the place of http.DefaultTransport.
type noTransport struct{}

// RoundTrip refuses every request.
func (noTransport) RoundTrip(*http.Request) (*http.Response, error) {
	return nil, errors.New("provider: no transport is configured")
}

// pause waits, or returns when ctx ends.
func pause(ctx context.Context, d time.Duration) error {
	t := time.NewTimer(d)
	defer t.Stop()
	select {
	case <-ctx.Done():
		return ctx.Err() //nolint:wrapcheck // the caller wraps it
	case <-t.C:
		return nil
	}
}

// Attempts and pauses of one call. A provider under load recovers in
// seconds; a longer wait it asks for is the caller's to decide on.
const (
	maxAttempts = 3
	firstPause  = time.Second
	longestWait = 20 * time.Second
)

// Complete sends a conversation and returns the answer. onText receives the
// text as it arrives; it may be nil. A call that failed before any text
// arrived is repeated when the reason is likely to pass; one that broke off
// later returns what arrived together with the error.
func (c *Client) Complete(ctx context.Context, req Request, onText func(string)) (Response, error) {
	body, err := json.Marshal(wireRequest(req))
	if err != nil {
		return Response{}, fmt.Errorf("provider.Complete: encode: %w", err)
	}
	wait := firstPause
	for attempt := 1; ; attempt++ {
		out, err := c.once(ctx, body, onText)
		var failed *failure
		if (err == nil || out.Text != "") && out.Usage.InputTokens == 0 && out.Usage.OutputTokens == 0 {
			out.Usage = Usage{InputTokens: req.estimate(), OutputTokens: EstimateTokens(len(out.Text)), Estimated: true}
		}
		if err == nil {
			return out, nil
		}
		if !errors.As(err, &failed) || !failed.passing || out.Text != "" || attempt == maxAttempts || failed.after > longestWait {
			return out, err
		}
		if err := c.cfg.Wait(ctx, max(wait, failed.after)); err != nil {
			return Response{}, fmt.Errorf("provider.Complete: %w", err)
		}
		wait *= 2
	}
}

// failure is a failed call with what decides on another attempt.
type failure struct {
	err error
	// passing is true when the same call may succeed a little later.
	passing bool
	// after is how long the provider asks to wait.
	after time.Duration
}

// Error returns the message of the error with its PLX code.
func (f *failure) Error() string { return f.err.Error() }

// Unwrap returns the error with its PLX code.
func (f *failure) Unwrap() error { return f.err }

// errIdle ends a call whose provider went silent.
var errIdle = errors.New("the provider sent nothing for too long")

// once makes one attempt.
func (c *Client) once(ctx context.Context, body []byte, onText func(string)) (Response, error) {
	ctx, cancel := context.WithCancelCause(ctx)
	defer cancel(nil)
	idle := time.AfterFunc(c.cfg.IdleTimeout, func() { cancel(errIdle) })
	defer idle.Stop()

	r, err := http.NewRequestWithContext(ctx, http.MethodPost, c.url, bytes.NewReader(body))
	if err != nil {
		return Response{}, plxerr.New(plxerr.AIProviderUnreachable, "the provider's address is not a URL")
	}
	r.Header.Set("Content-Type", "application/json")
	r.Header.Set("Accept", "text/event-stream, application/json")
	if c.cfg.Credential != "" {
		r.Header.Set("Authorization", "Bearer "+c.cfg.Credential)
	}
	resp, err := c.http.Do(r)
	if err != nil {
		return Response{}, unreachable(ctx, err)
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		return Response{}, refusal(resp)
	}
	alive := func() { idle.Reset(c.cfg.IdleTimeout) }
	alive()
	out, err := read(resp, c.cfg.ResponseBytes, alive, onText)
	if err != nil && ctx.Err() != nil {
		return out, unreachable(ctx, ctx.Err())
	}
	return out, err
}

// unreachable words a failed connection. The cause stays inside: it can name
// addresses of the operator's network.
func unreachable(ctx context.Context, err error) error {
	if cause := context.Cause(ctx); errors.Is(cause, errIdle) {
		return &failure{err: plxerr.Wrap(plxerr.AIProviderUnreachable, cause, "the provider did not answer in time")}
	}
	if ctx.Err() != nil {
		return fmt.Errorf("provider.Complete: %w", ctx.Err())
	}
	return &failure{passing: true, err: plxerr.Wrap(plxerr.AIProviderUnreachable, err, "the provider cannot be reached")}
}

// maxErrorBytes bounds how much of an error answer is read.
const maxErrorBytes = 64 << 10

// refusal turns an error status into an error. Only the provider's own error
// code reaches the message, never its text: some repeat the credential or
// the conversation.
func refusal(resp *http.Response) error {
	data, _ := io.ReadAll(io.LimitReader(resp.Body, maxErrorBytes))
	kind := errorKind(data)
	detail := fmt.Sprintf("status %d", resp.StatusCode)
	if kind != "" {
		detail += ", " + kind
	}
	switch {
	case resp.StatusCode == http.StatusUnauthorized, resp.StatusCode == http.StatusForbidden:
		return &failure{err: plxerr.New(plxerr.AICredentialRefused, "the provider refused the credential (%s)", detail)}
	case resp.StatusCode == http.StatusTooManyRequests:
		return &failure{
			err:     plxerr.New(plxerr.AIProviderRateLimited, "the provider takes no more requests for now (%s)", detail),
			passing: kind != "insufficient_quota", after: retryAfter(resp.Header.Get("Retry-After")),
		}
	case resp.StatusCode == http.StatusRequestEntityTooLarge || kind == "context_length_exceeded":
		return &failure{err: plxerr.New(plxerr.AIContextTooLarge, "the request is larger than the model takes (%s)", detail)}
	case resp.StatusCode >= http.StatusInternalServerError:
		return &failure{passing: true, err: plxerr.New(plxerr.AIProviderUnreachable, "the provider failed (%s)", detail)}
	}
	return &failure{err: plxerr.New(plxerr.AIProviderAnswerInvalid, "the provider refused the request (%s)", detail)}
}

// errorKind reads the provider's error code, if it is a plain word.
func errorKind(data []byte) string {
	var body struct {
		Error struct {
			Code any    `json:"code"`
			Type string `json:"type"`
		} `json:"error"`
	}
	if json.Unmarshal(data, &body) != nil {
		return ""
	}
	code, _ := body.Error.Code.(string)
	for _, kind := range []string{code, body.Error.Type} {
		if isWord(kind) {
			return kind
		}
	}
	return ""
}

// isWord reports whether a text is a short code such as `invalid_api_key`.
func isWord(s string) bool {
	const longest = 48
	if s == "" || len(s) > longest {
		return false
	}
	return strings.Trim(s, "abcdefghijklmnopqrstuvwxyz_") == ""
}

// retryAfter reads the header's seconds; zero when absent or a date.
func retryAfter(header string) time.Duration {
	d, err := time.ParseDuration(strings.TrimSpace(header) + "s")
	if err != nil || d < 0 {
		return 0
	}
	return d
}

// bytesPerToken is what JSON and English text measure at over common
// tokenizers, rounded down so that the estimate errs on the high side.
const bytesPerToken = 3

// EstimateTokens estimates the tokens of a text by its size.
func EstimateTokens(size int) int { return (size + bytesPerToken - 1) / bytesPerToken }

// tokensPerImage is what an image counts for in an estimate. Providers scale
// images down, so their size in bytes says nothing.
const tokensPerImage = 1_500

// estimate estimates the tokens of a request.
func (r Request) estimate() int {
	size, images := 0, 0
	for _, m := range r.Messages {
		size += len(m.Text)
		images += len(m.Images)
	}
	if r.Format == FormatStrict || r.Format == FormatSchema {
		size += len(r.Schema)
	}
	return EstimateTokens(size) + images*tokensPerImage
}

// The JSON of a request.
type (
	wireMessage struct {
		Role Role `json:"role"`
		// Content is a string, or a list of parts when there are images.
		Content any `json:"content"`
	}
	wirePart struct {
		Type     string     `json:"type"`
		Text     string     `json:"text,omitempty"`
		ImageURL *wireImage `json:"image_url,omitempty"`
	}
	wireImage struct {
		URL string `json:"url"`
	}
	wireSchema struct {
		Name   string          `json:"name"`
		Strict bool            `json:"strict"`
		Schema json.RawMessage `json:"schema"`
	}
	wireFormat struct {
		Type       string      `json:"type"`
		JSONSchema *wireSchema `json:"json_schema,omitempty"`
	}
	wireStream struct {
		IncludeUsage bool `json:"include_usage"`
	}
	wireBody struct {
		Model               string        `json:"model"`
		Messages            []wireMessage `json:"messages"`
		Stream              bool          `json:"stream"`
		StreamOptions       *wireStream   `json:"stream_options,omitempty"`
		ResponseFormat      *wireFormat   `json:"response_format,omitempty"`
		MaxTokens           int           `json:"max_tokens,omitempty"`
		MaxCompletionTokens int           `json:"max_completion_tokens,omitempty"`
	}
)

// wireRequest spells a request the way the model's profile says.
func wireRequest(req Request) wireBody {
	body := wireBody{Model: req.Model, Stream: true}
	for _, m := range req.Messages {
		body.Messages = append(body.Messages, wireMessage{Role: m.Role, Content: content(m)})
	}
	if !req.Profile.NoStreamUsage {
		body.StreamOptions = &wireStream{IncludeUsage: true}
	}
	if req.Profile.CompletionTokens {
		body.MaxCompletionTokens = req.MaxTokens
	} else {
		body.MaxTokens = req.MaxTokens
	}
	switch req.Format {
	case FormatStrict, FormatSchema:
		body.ResponseFormat = &wireFormat{Type: "json_schema", JSONSchema: &wireSchema{Name: "answer", Strict: req.Format == FormatStrict, Schema: req.Schema}}
	case FormatJSON:
		body.ResponseFormat = &wireFormat{Type: "json_object"}
	case FormatText:
	}
	return body
}

// content writes a message's text, or its text and images.
func content(m Message) any {
	if len(m.Images) == 0 {
		return m.Text
	}
	parts := []wirePart{{Type: "text", Text: m.Text}}
	for _, img := range m.Images {
		data := "data:" + img.MediaType + ";base64," + base64.StdEncoding.EncodeToString(img.Data)
		parts = append(parts, wirePart{Type: "image_url", ImageURL: &wireImage{URL: data}})
	}
	return parts
}
