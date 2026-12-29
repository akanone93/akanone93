// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchantest

import (
	"context"
	"crypto/sha256"
	"errors"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// Keys gives every app a key of its own.
type Keys struct{}

// SessionKey returns the app's key.
func (Keys) SessionKey(_ context.Context, organization, app string) ([]byte, string, error) {
	sum := sha256.Sum256([]byte(organization + "/" + app))
	return sum[:], "k1", nil
}

// OpenKey returns the app's key, and an error for another ID.
func (k Keys) OpenKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	key, current, err := k.SessionKey(ctx, organization, app)
	if id != current {
		return nil, errors.New("textchantest: there is no such key")
	}
	return key, err
}

// Hosts makes hosts that reach nothing and remembers for which steps.
type Hosts struct {
	mu     sync.Mutex
	scopes []textchan.Scope
}

// Host remembers the scope and returns a nil host.
func (h *Hosts) Host(_ context.Context, s textchan.Scope) (textrt.Host, error) {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.scopes = append(h.scopes, s)
	return nil, nil
}

// Scopes is the scopes asked for so far.
func (h *Hosts) Scopes() []textchan.Scope {
	h.mu.Lock()
	defer h.mu.Unlock()
	return append([]textchan.Scope(nil), h.scopes...)
}

// Results remembers what was sent.
type Results struct {
	// Err is what Send returns.
	Err error

	mu   sync.Mutex
	sent []textchan.Result
}

// Send remembers a result.
func (r *Results) Send(_ context.Context, result textchan.Result) error {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.sent = append(r.sent, result)
	return r.Err
}

// Texts is the first text of every result, in order.
func (r *Results) Texts() []string {
	r.mu.Lock()
	defer r.mu.Unlock()
	out := []string{}
	for _, s := range r.sent {
		out = append(out, s.Screen.Body[0].Text)
	}
	return out
}

// Sent is the results so far.
func (r *Results) Sent() []textchan.Result {
	r.mu.Lock()
	defer r.mu.Unlock()
	return append([]textchan.Result(nil), r.sent...)
}

// NewEngine returns an engine with these fakes for whatever o leaves out,
// and drains it at the end of the test.
func NewEngine(t testing.TB, o textchan.Options) *textchan.Engine {
	t.Helper()
	if o.Executor == nil {
		o.Executor = &App{}
	}
	if o.Cache == nil {
		o.Cache = cache.NewMemory(o.Now)
	}
	if o.Keys == nil {
		o.Keys = Keys{}
	}
	if o.Hosts == nil {
		o.Hosts = &Hosts{}
	}
	if o.Results == nil {
		o.Results = &Results{}
	}
	if o.Limits.IsZero() {
		o.Limits = limits.Defaults()
	}
	e, err := textchan.New(o)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { Drain(t, e) })
	return e
}

// Drain waits for the work of an engine.
func Drain(t testing.TB, e *textchan.Engine) {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.WithoutCancel(t.Context()), 10*time.Second)
	defer cancel()
	if err := e.Drain(ctx); err != nil {
		t.Fatal(err)
	}
}
