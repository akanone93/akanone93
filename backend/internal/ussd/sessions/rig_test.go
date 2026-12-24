// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"log/slog"
	"regexp"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/textchantest"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrun"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

// What must be found nowhere but on the screen: the number of the caller.
const number = "+251911223344"

var bank = routing.AppRef{Organization: "org", App: "bank", Environment: "env"}

// keys are the keys of every app. The hash of a number does not show it.
type keys struct{ textchantest.Keys }

func (k keys) NumberHash(ctx context.Context, organization, app, number string) (string, error) {
	key, _, err := k.SessionKey(ctx, organization, app)
	return fmt.Sprintf("%x", sum(key, []byte(number))), err
}

// routes are the short codes of the tests, by code and sub-code.
type routes struct {
	mu       sync.Mutex
	targets  map[string]routing.Target
	settings routing.Settings
	err      error
}

func (r *routes) set(f func(*routes)) {
	r.mu.Lock()
	defer r.mu.Unlock()
	f(r)
}

func (r *routes) Resolve(_ context.Context, d routing.Dial) (routing.Target, error) {
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.err != nil {
		return routing.Target{}, r.err
	}
	if t, ok := r.targets[d.Code+"*"+d.SubCode]; ok {
		return t, nil
	}
	if t, ok := r.targets[d.Code]; ok {
		t.Rest = d.SubCode
		return t, nil
	}
	return routing.Target{}, plxerr.New(plxerr.ShortCodeUnavailable, "the short code is not in service")
}

func (r *routes) Settings(context.Context, routing.AppRef) (routing.Settings, error) {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.settings, nil
}

// releases are what the api role serves.
type releases struct {
	mu     sync.Mutex
	all    map[int64]*textrt.Release
	latest int64
	starts int
}

func (r *releases) serving(sequence int64) (*release.Serving, error) {
	rel := r.all[sequence]
	if rel == nil {
		return nil, plxerr.New(plxerr.TextReleaseUnavailable, "the release is gone")
	}
	return &release.Serving{Release: rel, Sequence: sequence, Control: release.NewControlView(&controldoc.Document{}, time.Now)}, nil
}

func (r *releases) For(context.Context, release.Ref, release.Caller) (*release.Serving, error) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.starts++
	return r.serving(r.latest)
}

func (r *releases) Pinned(_ context.Context, _ release.Ref, sequence int64) (*release.Serving, error) {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.serving(sequence)
}

// watched is a cache that remembers its keys and values and can fail.
type watched struct {
	textchan.Cache

	mu   sync.Mutex
	seen [][]byte
	down atomic.Bool
}

func (w *watched) note(parts ...[]byte) error {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.seen = append(w.seen, parts...)
	if w.down.Load() {
		return errors.New("the cache is away")
	}
	return nil
}

func (w *watched) Get(ctx context.Context, key string) ([]byte, bool, error) {
	if err := w.note([]byte(key)); err != nil {
		return nil, false, err
	}
	return w.Cache.Get(ctx, key)
}

func (w *watched) Set(ctx context.Context, key string, value []byte, ttl time.Duration) error {
	if err := w.note([]byte(key), value); err != nil {
		return err
	}
	return w.Cache.Set(ctx, key, value, ttl)
}

func (w *watched) Increment(ctx context.Context, key string, ttl time.Duration) (int64, error) {
	if err := w.note([]byte(key)); err != nil {
		return 0, err
	}
	return w.Cache.Increment(ctx, key, ttl)
}

func (w *watched) CompareAndSwap(ctx context.Context, key string, old, value []byte, ttl time.Duration) (bool, error) {
	if err := w.note([]byte(key), value); err != nil {
		return false, err
	}
	return w.Cache.CompareAndSwap(ctx, key, old, value, ttl)
}

// journal is a log several instances write to.
type journal struct {
	mu  sync.Mutex
	buf bytes.Buffer
}

func (j *journal) Write(p []byte) (int, error) {
	j.mu.Lock()
	defer j.mu.Unlock()
	return j.buf.Write(p)
}

func (j *journal) String() string {
	j.mu.Lock()
	defer j.mu.Unlock()
	return j.buf.String()
}

// rig is an operator, a person with a phone, and instances of the server that
// take the events in turn (CHN-012).
type rig struct {
	t         testing.TB
	sim       *sim.Adapter
	instances []*sessions.Handler
	registers []*prometheus.Registry
	turn      atomic.Uint64
	twice     bool

	routes   *routes
	releases *releases
	cache    *watched
	log      *journal

	session string
	now     adapter.Reply
}

// HandleUSSD gives an event to the next instance, or to two of them.
func (r *rig) HandleUSSD(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
	next := func() (adapter.Reply, error) {
		return r.instances[r.turn.Add(1)%uint64(len(r.instances))].HandleUSSD(ctx, e)
	}
	first, err := next()
	if !r.twice || err != nil {
		return first, err
	}
	second, err := next()
	if first != second {
		r.t.Errorf("the same event was answered with %q and then with %q", first.Text, second.Text)
	}
	return second, err
}

func (r *rig) HandleDelivery(ctx context.Context, d adapter.DeliveryReport) error {
	return r.instances[0].HandleDelivery(ctx, d)
}

// newRig starts two instances that serve the bank under *847#. change alters
// their options.
func newRig(t testing.TB, change ...func(*sessions.Options)) *rig {
	t.Helper()
	r := &rig{
		t: t, log: &journal{}, cache: &watched{Cache: cache.NewMemory(nil)},
		routes:   &routes{targets: map[string]routing.Target{"847": {Kind: routing.KindApp, App: bank}}},
		releases: &releases{all: map[int64]*textrt.Release{1: fixture{sequence: 1}.release(t)}, latest: 1},
	}
	var ids atomic.Int64
	for range 2 {
		x, err := textrun.New(textrun.Options{
			Releases: r.releases,
			Service: func(ctx context.Context, app, environment string) (textrun.Service, error) {
				return textrun.Service{Ref: release.Ref{Organization: "org", App: app, Environment: environment, Channel: "production"}, Region: sessions.Region(ctx)}, nil
			},
		})
		if err != nil {
			t.Fatal(err)
		}
		registry := prometheus.NewRegistry()
		o := sessions.Options{
			Routes: r.routes, Executor: x, Cache: r.cache, Keys: keys{}, IndexKey: bytes.Repeat([]byte{7}, 32), Limits: limits.Defaults(),
			Parts: sessions.Parts{NewID: func() string { return fmt.Sprintf("id-%d", ids.Add(1)) }},
			Log:   slog.New(slog.NewTextHandler(r.log, &slog.HandlerOptions{Level: slog.LevelDebug})), Registerer: registry,
		}
		for _, f := range change {
			f(&o)
		}
		h, err := sessions.New(o)
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() {
			ctx, cancel := context.WithTimeout(context.WithoutCancel(t.Context()), 10*time.Second)
			defer cancel()
			if err := h.Drain(ctx); err != nil {
				t.Error(err)
			}
		})
		r.instances, r.registers = append(r.instances, h), append(r.registers, registry)
	}
	r.sim = sim.New(adapter.Config{ID: "simulated"})
	r.sim.Attach(r)
	return r
}

func (r *rig) dial(code string) *rig {
	r.t.Helper()
	var err error
	if r.session, r.now, err = r.sim.Dial(r.t.Context(), number, code); err != nil {
		r.t.Fatal(err)
	}
	return r
}

func (r *rig) types(text string) *rig {
	r.t.Helper()
	var err error
	if r.now, err = r.sim.Send(r.t.Context(), r.session, text); err != nil {
		r.t.Fatal(err)
	}
	return r
}

// choose types the number of an option.
func (r *rig) choose(label string) *rig {
	r.t.Helper()
	m := regexp.MustCompile(`(?m)^(\d+)\W+` + regexp.QuoteMeta(label) + `\W*$`).FindStringSubmatch(r.now.Text)
	if m == nil {
		r.t.Fatalf("there is no option %q on\n%s", label, r.now.Text)
	}
	return r.types(m[1])
}

// sees checks what is on the screen, and what is not for a text that begins
// with "!".
func (r *rig) sees(texts ...string) *rig {
	r.t.Helper()
	for _, x := range texts {
		absent, not := strings.CutPrefix(x, "!")
		if not == strings.Contains(r.now.Text, absent) {
			r.t.Errorf("%q does not hold for\n%s", x, r.now.Text)
		}
	}
	return r
}

// ends checks whether this was the last screen.
func (r *rig) ends(want bool) {
	r.t.Helper()
	if r.now.End != want {
		r.t.Errorf("the session ends: %t, want %t, on\n%s", r.now.End, want, r.now.Text)
	}
}

// events counts the events of an outcome over all instances.
func (r *rig) events(outcome string) (n float64) {
	r.t.Helper()
	for _, reg := range r.registers {
		families, err := reg.Gather()
		if err != nil {
			r.t.Fatal(err)
		}
		for _, f := range families {
			if f.GetName() != "plux_ussd_events_total" {
				continue
			}
			for _, m := range f.GetMetric() {
				for _, l := range m.GetLabel() {
					if l.GetName() == "outcome" && l.GetValue() == outcome {
						n += m.GetCounter().GetValue()
					}
				}
			}
		}
	}
	return n
}

// silent checks that none of the texts is in a log, a metric or the cache.
func (r *rig) silent(secrets ...string) {
	r.t.Helper()
	var metrics strings.Builder
	for _, reg := range r.registers {
		families, err := reg.Gather()
		if err != nil {
			r.t.Fatal(err)
		}
		for _, f := range families {
			metrics.WriteString(f.String())
		}
	}
	r.cache.mu.Lock()
	kept := slices.Clone(r.cache.seen)
	r.cache.mu.Unlock()
	if len(kept) == 0 {
		r.t.Error("the cache was not used; the check would prove nothing")
	}
	for _, s := range secrets {
		for _, form := range []string{s, strings.TrimPrefix(s, "+")} {
			if strings.Contains(r.log.String(), form) {
				r.t.Error("a log holds what it must not")
			}
			if strings.Contains(metrics.String(), form) {
				r.t.Error("a metric holds what it must not")
			}
			if slices.ContainsFunc(kept, func(b []byte) bool { return bytes.Contains(b, []byte(form)) }) {
				r.t.Error("the cache holds what it must not")
			}
		}
	}
}
