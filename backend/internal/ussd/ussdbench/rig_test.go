// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussdbench_test

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"log/slog"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"testing/fstest"
	"time"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrun"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
)

// pin is what the person types; workSteps is the length of the graph behind
// the "Work" button.
const (
	pin       = "4711"
	workSteps = 100
	appID     = "01d0c450-6c00-7000-8000-000000000001"
)

// bankRelease compiles the data conformance project with a button that calls
// the backend, asks for the PIN and says that it is done, and one whose graph
// is workSteps long.
func bankRelease(t testing.TB) *textrt.Release {
	t.Helper()
	dir := os.DirFS(filepath.Join("..", "..", "..", "..", "schema", "testdata", "documents", "data"))
	project := fstest.MapFS{}
	err := fs.WalkDir(dir, ".", func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		data, err := fs.ReadFile(dir, p)
		project[p] = &fstest.MapFile{Data: data}
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
	edit := func(name string, f func(doc map[string]any)) {
		var doc map[string]any
		if err := json.Unmarshal(project[name].Data, &doc); err != nil {
			t.Fatal(err)
		}
		f(doc)
		data, err := json.Marshal(doc)
		if err != nil {
			t.Fatal(err)
		}
		project[name] = &fstest.MapFile{Data: data}
	}
	edit("app.json", func(doc map[string]any) {
		doc["minRuntimeVersion"] = "0.6.0"
		doc["channels"] = map[string]any{"ussd": map[string]any{}}
	})
	edit("plugins/shop/plugin.json", func(doc map[string]any) {
		doc["channels"] = map[string]any{"ussd": map[string]any{"enabled": true, "label": "Tasks"}}
		// The list is there before the person gives their PIN.
		for _, source := range doc["dataSources"].([]any) {
			delete(source.(map[string]any)["config"].(map[string]any), "auth")
		}
	})
	edit("plugins/shop/pages/tasks.page.json", func(doc map[string]any) {
		column := doc["root"].(map[string]any)["slots"].(map[string]any)["body"].(map[string]any)
		children := column["children"].([]any)
		add := children[2].(map[string]any)
		add["events"] = pressed(
			`{"id": "create", "action": "apiCall", "input": {"operation": "tasks.createTask", "input": {"title": "New"}}, "onSuccess": "prove"}`,
			`{"id": "prove", "action": "biometricAuth", "input": {"reason": "To confirm"}, "branches": {"success": "done"}}`,
			`{"id": "done", "action": "showSnackbar", "input": {"message": "It is done"}}`)
		steps := make([]string, workSteps)
		for i := range steps {
			next := ""
			if i < workSteps-1 {
				next = fmt.Sprintf(`, "next": "s%d"`, i+1)
			}
			steps[i] = fmt.Sprintf(`{"id": "s%d", "action": "trackEvent", "input": {"name": "worked"}%s}`, i, next)
		}
		column["children"] = append(children, map[string]any{
			"id": "01d0c450-6c00-7000-8000-0000000000f0", "type": "FilledButton", "events": pressed(steps...),
			"slots": map[string]any{"child": map[string]any{"id": "01d0c450-6c00-7000-8000-0000000000f1", "type": "Text", "props": map[string]any{"data": "Work"}}},
		})
	})
	res := compiler.Compile(project, compiler.DefaultOptions())
	if res.App == nil {
		for _, d := range res.Diagnostics {
			t.Log(d.String())
		}
		t.Fatal("the project does not compile")
	}
	src := textrt.Source{App: textrt.Bundle{Hash: res.App.Hash, Data: res.App.Data}, Sequence: 1, Environment: "production"}
	for _, b := range res.Plugins {
		src.Plugins = append(src.Plugins, textrt.Bundle{Key: b.Key, Hash: b.Hash, Data: b.Data})
	}
	rel, err := textrt.Open(src, textrt.Options{Limits: limits.Defaults(), Features: func(string) bool { return true }})
	if err != nil {
		t.Fatal(err)
	}
	return rel
}

func pressed(steps ...string) map[string]any {
	return map[string]any{"onPressed": json.RawMessage(`{"steps": [` + strings.Join(steps, ",") + `]}`)}
}

// releases serves one release, with nothing switched off.
type releases struct{ rel *textrt.Release }

func (r releases) serving() *release.Serving {
	return &release.Serving{Release: r.rel, Sequence: 1, Control: release.NewControlView(nil, time.Now)}
}

func (r releases) For(context.Context, release.Ref, release.Caller) (*release.Serving, error) {
	return r.serving(), nil
}

func (r releases) Pinned(context.Context, release.Ref, int64) (*release.Serving, error) {
	return r.serving(), nil
}

// waited adds up how long one key press waited for the upstream, which is
// not Plux's time (NFR-052). It travels in the context.
type waited struct{}

// gated marks the events whose first call waits at the gate.
type gated struct{}

// upstream is the institution behind the gateway: it answers after delay,
// does what carries an idempotency key once, and counts.
type upstream struct {
	delay time.Duration
	// gate holds the first call of an event whose context has gated; nil for
	// none.
	gate func()

	mu sync.Mutex
	// sent and done count the requests and the effects of each key.
	sent, done map[string]int
}

func newUpstream(delay time.Duration) *upstream {
	return &upstream{delay: delay, sent: map[string]int{}, done: map[string]int{}}
}

var answers = map[string]string{
	"tasks":            `{"items": [{"id": "1", "title": "One", "done": false}], "next": null, "more": false}`,
	"count":            `{"total": 3}`,
	"profile":          `{"data": {"me": {"name": "Ada"}}}`,
	"tasks.createTask": `{"id": "9", "title": "New", "done": false}`,
}

func (u *upstream) call(ctx context.Context, c textrt.Call, stall func()) (textrt.Response, error) {
	if once, ok := ctx.Value(gated{}).(*sync.Once); ok && u.gate != nil {
		once.Do(u.gate)
	}
	start := time.Now()
	if u.delay > 0 {
		time.Sleep(u.delay)
	}
	if w, ok := ctx.Value(waited{}).(*atomic.Int64); ok {
		w.Add(int64(time.Since(start)))
	}
	name := c.Operation
	if name == "" {
		name = c.DataSource
	} else if !strings.Contains(name, ".") {
		name = c.DataSource + "." + name
	}
	if key := c.IdempotencyKey; key != "" {
		u.mu.Lock()
		u.sent[key]++
		u.done[key] = 1
		u.mu.Unlock()
		if stall != nil {
			stall()
		}
	}
	body, ok := answers[name]
	if !ok {
		return textrt.Response{Status: 404}, nil
	}
	return textrt.Response{Status: 200, Body: []byte(body)}, nil
}

// counts returns how many keys did something, and how many requests came.
func (u *upstream) counts() (effects, requests int) {
	u.mu.Lock()
	defer u.mu.Unlock()
	for key, n := range u.sent {
		effects += u.done[key]
		requests += n
	}
	return effects, requests
}

// host is what one step of a session reaches in the benchmark of the executor,
// which has no session handler around it. Its identifiers follow from
// the scope, so that a step that is run again repeats them (CHN-014).
type host struct {
	upstream *upstream
	scope    textchan.Scope
	ids      int
}

func (h *host) Call(ctx context.Context, c textrt.Call) (textrt.Response, error) {
	return h.upstream.call(ctx, c, nil)
}

func (*host) Invoke(context.Context, textrt.Invocation) (json.RawMessage, error) {
	return nil, errors.New("nothing is invoked")
}
func (*host) Store() textrt.Store                               { return noStore{} }
func (*host) SendSMS(context.Context, textrt.TemplateSMS) error { return nil }
func (*host) VerifyPIN(_ context.Context, secret string) (textrt.Identity, error) {
	return textrt.Identity{Authenticated: secret == pin}, nil
}

func (*host) Approve(context.Context, textrt.Transaction, string) (textrt.Approval, error) {
	return textrt.Approval{}, errors.New("nothing is approved")
}
func (*host) Emit(context.Context, textrt.Event)           {}
func (*host) Now() time.Time                               { return time.Now() }
func (h *host) Profile() textrt.ProfileStore               { return h }
func (*host) Load(context.Context) (textrt.Profile, error) { return textrt.Profile{}, nil }
func (*host) Save(context.Context, textrt.Profile) error   { return nil }
func (h *host) NewID() string {
	h.ids++
	return fmt.Sprintf("%s-%d-%d", h.scope.Session, h.scope.Step, h.ids)
}

type noStore struct{}

func (noStore) Get(context.Context, string, string) (textrt.Record, error) {
	return textrt.Record{}, nil
}
func (noStore) Put(context.Context, string, textrt.Record) (int64, error)          { return 1, nil }
func (noStore) Delete(context.Context, string, string, int64) error                { return nil }
func (noStore) List(context.Context, string, string, int) ([]textrt.Record, error) { return nil, nil }

// hosts makes the host of every step.
type hosts struct{ upstream *upstream }

func (h hosts) Host(_ context.Context, s textchan.Scope) (textrt.Host, error) {
	return &host{upstream: h.upstream, scope: s}, nil
}

func executor(t testing.TB, rel *textrt.Release) textchan.Executor {
	t.Helper()
	x, err := textrun.New(textrun.Options{
		Releases: releases{rel}, Log: slog.New(slog.NewTextHandler(t.Output(), nil)),
		Service: func(_ context.Context, app, environment string) (textrun.Service, error) {
			return textrun.Service{Ref: release.Ref{Organization: "org", App: app, Environment: environment, Channel: "stable"}}, nil
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	return x
}

// option returns the number of the choice with this label.
func option(screen, label string) (string, error) {
	m := regexp.MustCompile(`(?m)^(\d+)\W+` + regexp.QuoteMeta(label) + `\W*$`).FindStringSubmatch(screen)
	if m == nil {
		return "", fmt.Errorf("there is no option %q on\n%s", label, screen)
	}
	return m[1], nil
}
