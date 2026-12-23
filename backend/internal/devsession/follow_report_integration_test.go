// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession_test

import (
	"bytes"
	"context"
	"errors"
	"log/slog"
	"slices"
	"strings"
	"sync"
	"testing"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/devsession"
	"github.com/nightCode42/plux3/backend/internal/icons"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// refusingSigner cannot sign, as a signing backend that is down.
type refusingSigner struct{}

func (refusingSigner) SignDocument(context.Context, *dbgen.Queries, dbgen.Environment, []byte) ([]release.ManifestSignature, error) {
	return nil, plxerr.New(plxerr.PreconditionFailed, "the signing backend is unavailable")
}

// brokenDrafts is the fixture's draft with one page that does not parse.
type brokenDrafts struct{ drafts }

func (d brokenDrafts) DraftFiles(ctx context.Context, tx pgx.Tx, app string) (fstest.MapFS, error) {
	m, err := d.drafts.DraftFiles(ctx, tx, app)
	m[calculator] = &fstest.MapFile{Data: []byte("{")}
	return m, err
}

// splitReport is a shared layer that holds back the console event naming
// held — the last of a refused draft's report, whose errors come sorted by
// file — until a watcher of the console has ended a long poll without it and
// polls again: the report reaches the console over two polls, as it does when
// a loaded server appends it more slowly than a poll lasts (build log row
// 414). An empty held holds nothing back.
type splitReport struct {
	devsession.SharedLayer
	held    string
	release chan struct{}
	mu      sync.Mutex
	holding bool
	polls   int
}

func (s *splitReport) LogAppend(ctx context.Context, log string, maxLen int64, ttl time.Duration, payload []byte) (string, error) {
	if s.held != "" && strings.HasSuffix(log, ":events") && bytes.Contains(payload, []byte(s.held)) {
		s.mu.Lock()
		s.holding = true
		s.mu.Unlock()
		select {
		case <-s.release:
		case <-ctx.Done():
		}
	}
	return s.SharedLayer.LogAppend(ctx, log, maxLen, ttl, payload) //nolint:wrapcheck // a test
}

// IncrementBy counts the polls of the console once the event is held back:
// each reads the session's sequence first, adding nothing to it. The first
// poll after it is held sees the rest of the report; the second releases it.
func (s *splitReport) IncrementBy(ctx context.Context, key string, n int64, ttl time.Duration) (int64, error) {
	if n == 0 && strings.HasSuffix(key, ":seq") {
		s.mu.Lock()
		if s.holding {
			s.polls++
			if s.polls == 2 {
				close(s.release)
			}
		}
		s.mu.Unlock()
	}
	return s.SharedLayer.IncrementBy(ctx, key, n, ttl) //nolint:wrapcheck // a test
}

// syncBuffer is a log destination the relay's goroutines may write to.
type syncBuffer struct {
	mu  sync.Mutex
	buf bytes.Buffer
}

func (b *syncBuffer) Write(p []byte) (int, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.buf.Write(p) //nolint:wrapcheck // a test
}

func (b *syncBuffer) String() string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.buf.String()
}

// Verifies: DEV-010, STU-130.
// A Studio session whose draft cannot reach its devices says why: a device
// that connects is sent nothing, and the session's console receives the
// failure as an error event — for a draft that does not compile, the
// compiler's own errors, naming the file — the server's log a warning that
// names the codes and not the messages, which may quote the draft.
func TestWelcome_UnpushedDraftIsReported_DEV_010_STU_130(t *testing.T) {
	cases := []struct {
		name   string
		drafts devsession.DraftSource
		signer devsession.ManifestSigner
		code   string
		// names is a file one of the console's errors must name: where the draft fails.
		names string
	}{
		{"unsigned", drafts{t}, refusingSigner{}, plxerr.PreconditionFailed.String(), ""},
		{"does not compile", brokenDrafts{drafts{t}}, nil, "", calculator},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			logs := &syncBuffer{}
			late := &lateSigner{}
			r := newRelayWith(t, nil, func(o *devsession.Options) {
				o.Shared, o.Drafts, o.Signer = &splitReport{SharedLayer: sharedLayer(t), held: tc.names, release: make(chan struct{})}, tc.drafts, tc.signer
				if tc.signer == nil {
					o.Signer = late
				}
				o.Log = slog.New(slog.NewTextHandler(logs, nil))
				o.CompileOptions = func(context.Context, pgx.Tx, string, string, string) (compiler.Options, error) {
					co := compiler.DefaultOptions()
					co.IconFont = func(set icons.Set, names []string) ([]byte, error) { return []byte(string(set)), nil }
					return co, nil
				}
			})
			late.f = r.fixture
			t.Cleanup(r.svc.Close)
			ctx := context.Background()
			s, _, err := r.svc.CreateSessionOfKind(ctx, r.Developer, r.App, r.Envs["development"], devsession.KindStudio)
			if err != nil {
				t.Fatal(err)
			}
			d := r.pairDevice(t, s.ID, "device-1")
			r.connect(t, d.Ticket, d.key, &pluxv1.DevDeviceHello{})

			errs, err := consoleErrors(ctx, r, s.ID, tc.names)
			if err != nil {
				t.Fatal(err)
			}
			if len(errs) == 0 {
				t.Fatal("the session's console received no error for the draft that was not pushed")
			}
			for _, e := range errs {
				if e.GetSeverity() != pluxv1.Severity_SEVERITY_ERROR || e.GetError().GetCode() == "" || e.GetError().GetMessage() == "" {
					t.Errorf("console error %v, want a coded error with a message", e)
				}
			}
			if tc.code != "" && errs[0].GetError().GetCode() != tc.code {
				t.Errorf("console error code %q, want %q", errs[0].GetError().GetCode(), tc.code)
			}
			if tc.names != "" {
				named := false
				for _, e := range errs {
					named = named || strings.Contains(e.GetError().GetMessage(), tc.names)
				}
				if !named {
					t.Errorf("no console error names %s, where the draft fails: %v", tc.names, errs)
				}
			}
			if n := len(r.Audit(t, "devsession.patched")); n != 0 {
				t.Errorf("%d pushes were audited for a draft that was not pushed", n)
			}
			logged := logs.String()
			if !strings.Contains(logged, "the draft was not pushed") || !strings.Contains(logged, s.ID) ||
				!strings.Contains(logged, errs[0].GetError().GetCode()) {
				t.Errorf("the server's log %q does not name the session and the code", logged)
			}
			if strings.Contains(logged, errs[0].GetError().GetMessage()) {
				t.Errorf("the server's log %q quotes the message %q", logged, errs[0].GetError().GetMessage())
			}
		})
	}
}

// consoleErrors reads the error events of a session's console until one
// names naming (until the first ones when naming is empty), waiting up to a
// few seconds, and returns what it read. The server appends a report one
// event at a time, so a long poll may end in the middle of one: each poll
// resumes after the last event the one before saw, as WatchFor asks of a
// long-polling watcher, until the report holds what the caller looks for
// (build log row 414).
func consoleErrors(ctx context.Context, r *relay, sessionID, naming string) ([]*pluxv1.ErrorEvent, error) {
	var (
		errs  []*pluxv1.ErrorEvent
		after uint64
	)
	found := func() bool {
		return slices.ContainsFunc(errs, func(e *pluxv1.ErrorEvent) bool {
			return strings.Contains(e.GetError().GetMessage(), naming)
		})
	}
	deadline := time.Now().Add(5 * time.Second)
	for !found() && time.Now().Before(deadline) {
		err := r.svc.WatchFor(ctx, r.Developer, sessionID, nil, after, 200*time.Millisecond, func(ev *pluxv1.DevEvent) error {
			after = max(after, ev.GetSequence())
			if e := ev.GetError(); e != nil {
				errs = append(errs, e)
			}
			return nil
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // a test
		}
	}
	if len(errs) == 0 {
		return nil, errors.New("no error event within the wait")
	}
	return errs, nil
}
