// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package parts_test

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"testing"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/textchan/textchantest"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions/parts"
)

const number = "+251911223344"

type keys struct{ textchantest.Keys }

func (keys) NumberHash(context.Context, string, string, string) (string, error) {
	return fmt.Sprintf("%x", sha256.Sum256([]byte("person"))), nil
}

type routes struct{}

func (routes) Resolve(context.Context, routing.Dial) (routing.Target, error) {
	return routing.Target{Kind: routing.KindApp, App: routing.AppRef{Organization: "org", App: "bank", Environment: "env"}}, nil
}

func (routes) Settings(context.Context, routing.AppRef) (routing.Settings, error) {
	return routing.Settings{}, nil
}

type releases struct{ rel *textrt.Release }

func (r releases) serving() (*release.Serving, error) {
	return &release.Serving{
		Release: r.rel, Sequence: 1, Control: release.NewControlView(&controldoc.Document{}, time.Now), Environment: "production",
	}, nil
}

func (r releases) For(context.Context, release.Ref, release.Caller) (*release.Serving, error) {
	return r.serving()
}

func (r releases) Pinned(context.Context, release.Ref, int64) (*release.Serving, error) {
	return r.serving()
}

// seen keeps what a part is handed while a session runs.
type seen struct {
	ctx  context.Context //nolint:containedctx // The test looks into it.
	step sessions.Step
}

func (s *seen) SendTemplate(ctx context.Context, step sessions.Step, _ textrt.TemplateSMS) error {
	s.ctx, s.step = context.WithoutCancel(ctx), step
	return nil
}

func (*seen) SendText(context.Context, sessions.Step, string, string) error { return nil }

// inSession runs a session up to its SMS and returns the context and the step
// of it.
func inSession(t *testing.T, set limits.Set) *seen {
	t.Helper()
	out := &seen{}
	h, err := sessions.New(sessions.Options{
		Routes: routes{}, Releases: releases{releaseOf(t, "plux")}, Cache: cache.NewMemory(nil), Keys: keys{},
		IndexKey: bytes.Repeat([]byte{7}, 32), Limits: set, Parts: sessions.Parts{NewID: func() string { return "id" }, Messages: out},
		Log: slog.New(slog.DiscardHandler), Registerer: prometheus.NewRegistry(),
	})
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
	phone := sim.New(adapter.Config{ID: "sim"})
	phone.Attach(h)
	id, reply, err := phone.Dial(t.Context(), number, "*847#")
	for range 3 {
		if err != nil || out.ctx != nil || reply.End {
			break
		}
		reply, err = phone.Send(t.Context(), id, "1")
	}
	if err != nil || out.ctx == nil {
		t.Fatalf("no SMS was asked for: %v\n%s", err, reply.Text)
	}
	return out
}

// Verifies: LIM-002.
//
// Inside a session the settings of its release and the limits of its app hold;
// outside one nobody may write to others, and the limits are the
// installation's.
func TestWhatHoldsInASession_LIM_002(t *testing.T) {
	t.Parallel()
	app, err := limits.Defaults().Tighten(limits.UserDataRecordBytes, limits.ScopeApp, 100)
	if err != nil {
		t.Fatal(err)
	}
	in := inSession(t, app)
	of := parts.Limits(limits.Defaults())
	got, err := of(in.ctx, "org", "bank")
	if err != nil || got.Get(limits.UserDataRecordBytes) != 100 {
		t.Errorf("in a session: %d, %v", got.Get(limits.UserDataRecordBytes), err)
	}
	got, err = of(t.Context(), "org", "bank")
	if err != nil || got.Get(limits.UserDataRecordBytes) != limits.Defaults().Get(limits.UserDataRecordBytes) {
		t.Errorf("outside one: %d, %v", got.Get(limits.UserDataRecordBytes), err)
	}

	want, _ := release.Settings{}.Get(settings.SmsAnyRecipient)
	if v, err := parts.AnyRecipient(in.ctx, noScope); err != nil || v != want.Text() || v == "" {
		t.Errorf("in a session: %q, %v", v, err)
	}
	if v, err := parts.AnyRecipient(t.Context(), noScope); err != nil || v != "" {
		t.Errorf("outside one: %q, %v", v, err)
	}
}

// Verifies: CHN-015.
//
// The store is the one of the mode the app has chosen. A person the
// institution does not know has no data with Plux, and an app that has chosen
// nothing has no store.
func TestStoresRefuse_CHN_015(t *testing.T) {
	t.Parallel()
	storageOf := func(context.Context, sessions.Step) (userdata.Delegate, error) { return userdata.Delegate{}, nil }
	set := parts.Limits(limits.Defaults())
	hosted := &userdata.Hosted{}
	for name, c := range map[string]struct {
		hosted *userdata.Hosted
		of     parts.StorageOf
		set    userdata.LimitsFunc
	}{
		"no store": {of: storageOf, set: set}, "no delegates": {hosted: hosted, set: set}, "no limits": {hosted: hosted, of: storageOf},
	} {
		if _, err := parts.Stores(c.hosted, c.of, c.set); err == nil {
			t.Errorf("%s: taken", name)
		}
	}
	stores, err := parts.Stores(hosted, storageOf, set)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := stores(t.Context(), sessions.Step{}); err == nil {
		t.Error("a step without its release has a store")
	}
	for name, c := range map[string]struct {
		mode string
		want plxerr.Code
	}{
		"nobody, with Plux": {mode: "plux", want: plxerr.PreconditionFailed},
		"no mode":           {want: plxerr.UserDataModeUnset},
	} {
		_, err := stores(t.Context(), sessions.Step{Serving: &release.Serving{Release: releaseOf(t, c.mode)}})
		if code, _ := plxerr.CodeOf(err); code != c.want {
			t.Errorf("%s: %v", name, err)
		}
	}
}

// Verifies: CHN-017.
//
// Where the institution keeps the data, its delegate is found for the step
// that asks, and a delegate that cannot be found is the answer of the store.
func TestTheInstitutionsStore_CHN_017(t *testing.T) {
	t.Parallel()
	server, err := delegatetest.New(delegatetest.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	transport, err := server.Transport(time.Minute, 1<<20)
	if err != nil {
		t.Fatal(err)
	}
	away := errors.New("no delegate")
	var asked []string
	var fail error
	stores, err := parts.Stores(&userdata.Hosted{}, func(_ context.Context, s sessions.Step) (userdata.Delegate, error) {
		asked = append(asked, s.User)
		return userdata.Delegate{EnvironmentID: "env", App: "bank", Environment: "production", Transport: transport}, fail
	}, parts.Limits(limits.Defaults()))
	if err != nil {
		t.Fatal(err)
	}
	step := sessions.Step{User: "cust-1", Serving: &release.Serving{Release: releaseOf(t, "institution")}}
	step.Organization, step.App, step.Environment = "org", "bank", "env"
	store, err := stores(t.Context(), step)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := store.Put(t.Context(), "notes", textrt.Record{Key: "a", Value: json.RawMessage(`"kept"`)}); err != nil {
		t.Fatal(err)
	}
	if got, err := store.Get(t.Context(), "notes", "a"); err != nil || string(got.Value) != `"kept"` {
		t.Errorf("the record is %s, %v", got.Value, err)
	}
	if len(asked) == 0 || asked[0] != "cust-1" || len(server.Requests("put")) != 1 {
		t.Errorf("asked for %q", strings.Join(asked, " "))
	}
	fail = away
	if _, err := store.Get(t.Context(), "notes", "a"); err == nil {
		t.Error("a delegate that cannot be found answered")
	}
}
