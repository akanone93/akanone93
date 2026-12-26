// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan_test

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"runtime"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/testchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/textchantest"
)

// pin is what the tests type for a secret; it may turn up nowhere.
const pin = "739154"

// TestMain fails when a goroutine of the engine outlives the tests: every
// run must end, whatever its session came to (CHN-020).
func TestMain(m *testing.M) {
	code := m.Run()
	deadline := time.Now().Add(5 * time.Second)
	for code == 0 {
		buf := make([]byte, 1<<20)
		stacks := string(buf[:runtime.Stack(buf, true)])
		if !strings.Contains(stacks, "textchan.(*") {
			break
		}
		if time.Now().After(deadline) {
			fmt.Fprintln(os.Stderr, "goroutines of the engine are left:\n"+stacks)
			code = 1
		}
		time.Sleep(10 * time.Millisecond)
	}
	os.Exit(code)
}

// clock is a clock that a test moves.
type clock struct {
	mu sync.Mutex
	t  time.Time
}

func newClock() *clock { return &clock{t: time.Date(2026, 12, 1, 9, 0, 0, 0, time.UTC)} }

func (c *clock) now() time.Time {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.t
}

func (c *clock) advance(d time.Duration) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.t = c.t.Add(d)
}

// logs collects a log for reading.
type logs struct {
	mu sync.Mutex
	b  bytes.Buffer
}

func (l *logs) Write(p []byte) (int, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.b.Write(p)
}

func (l *logs) String() string {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.b.String()
}

func (l *logs) logger() *slog.Logger { return slog.New(slog.NewTextHandler(l, nil)) }

var errCache = errors.New("the cache does not answer")

// spy is a cache that knows its keys and can fail.
type spy struct {
	textchan.Cache
	mu    sync.Mutex
	calls int
	keys  []string
	// fails says whether the n-th call from one fails.
	fails func(n int) bool
}

func (s *spy) call(key string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.calls++
	if !slices.Contains(s.keys, key) {
		s.keys = append(s.keys, key)
	}
	if s.fails != nil && s.fails(s.calls) {
		return errCache
	}
	return nil
}

// find returns the only key with a prefix.
func (s *spy) find(t *testing.T, prefix string) string {
	t.Helper()
	s.mu.Lock()
	defer s.mu.Unlock()
	var found []string
	for _, k := range s.keys {
		if strings.HasPrefix(k, prefix) {
			found = append(found, k)
		}
	}
	if len(found) != 1 {
		t.Fatalf("%d keys begin with %s, want 1", len(found), prefix)
	}
	return found[0]
}

func (s *spy) Get(ctx context.Context, key string) ([]byte, bool, error) {
	if err := s.call(key); err != nil {
		return nil, false, err
	}
	return s.Cache.Get(ctx, key)
}

func (s *spy) SetNX(ctx context.Context, key string, value []byte, ttl time.Duration) (bool, error) {
	if err := s.call(key); err != nil {
		return false, err
	}
	return s.Cache.SetNX(ctx, key, value, ttl)
}

func (s *spy) Delete(ctx context.Context, key string) error {
	if err := s.call(key); err != nil {
		return err
	}
	return s.Cache.Delete(ctx, key)
}

func (s *spy) CompareAndSwap(ctx context.Context, key string, old, value []byte, ttl time.Duration) (bool, error) {
	if err := s.call(key); err != nil {
		return false, err
	}
	return s.Cache.CompareAndSwap(ctx, key, old, value, ttl)
}

func (s *spy) CompareAndDelete(ctx context.Context, key string, old []byte) (bool, error) {
	if err := s.call(key); err != nil {
		return false, err
	}
	return s.Cache.CompareAndDelete(ctx, key, old)
}

// bench is an engine on the test channel with its fakes in reach.
type bench struct {
	*textchan.Engine
	t       *testing.T
	app     *textchantest.App
	clock   *clock
	cache   *spy
	results *textchantest.Results
	hosts   *textchantest.Hosts
	logs    *logs
}

// newBench returns a bench. With limits in milliseconds or counts the engine
// has those in place of the defaults.
func newBench(t *testing.T, app *textchantest.App, tight map[limits.Key]int64) *bench {
	t.Helper()
	b := &bench{t: t, app: app, clock: newClock(), results: &textchantest.Results{}, hosts: &textchantest.Hosts{}, logs: &logs{}}
	b.cache = &spy{Cache: cache.NewMemory(b.clock.now)}
	set := limits.Defaults()
	for k, v := range tight {
		var err error
		if set, err = set.Tighten(k, limits.ScopeInstallation, v); err != nil {
			t.Fatal(err)
		}
	}
	b.Engine = textchantest.NewEngine(t, textchan.Options{
		Channel: testchan.Channel{}, Executor: app, Cache: b.cache, Results: b.results, Hosts: b.hosts,
		Limits: set, Now: b.clock.now, Log: b.logs.logger(),
	})
	return b
}

func begin(session string) textchan.Contact {
	return textchan.Contact{Kind: textchan.Begin, Session: session, Organization: "o", App: "a", Environment: "e", Person: "person-1", Sequence: 1}
}

// step is a reply with a number; zero for a gateway without.
func step(session string, sequence uint64, sent string) textchan.Contact {
	c := begin(session)
	c.Kind, c.Sequence, c.Sent = textchan.Step, sequence, sent
	return c
}

func over(session string, kind textchan.Kind) textchan.Contact {
	c := begin(session)
	c.Kind, c.Sequence = kind, 0
	return c
}

// sees makes a contact and checks the text; an empty code stands for no
// error, and any error ends the session.
func (b *bench) sees(c textchan.Contact, want string, code plxerr.Code) textchan.Text {
	b.t.Helper()
	got, err := b.Handle(b.t.Context(), c)
	if have, _ := plxerr.CodeOf(err); have != code || (err != nil) != (code != 0) {
		b.t.Fatalf("%s: got the error %v, want the code %v", c.Kind, err, code)
	}
	if !strings.Contains(got.Body, want) {
		b.t.Fatalf("%s: got %q, want %q in it", c.Kind, got.Body, want)
	}
	if err != nil && !got.End {
		b.t.Fatalf("%s: the text next to an error goes on", c.Kind)
	}
	return got
}

// toPIN begins a session and brings it to the PIN, the first page with
// something unfinished. Its last step has the number 3.
func (b *bench) toPIN(session string) {
	b.t.Helper()
	b.sees(begin(session), "2=Transfer", 0)
	b.sees(step(session, 2, "2"), "P:Amount", 0)
	b.sees(step(session, 3, "50"), "P:PIN", 0)
}

// told checks what the person was sent once the engine is at rest.
func (b *bench) told(want ...string) {
	b.t.Helper()
	textchantest.Drain(b.t, b.Engine)
	if got := b.results.Texts(); !slices.Equal(got, want) {
		b.t.Fatalf("the person was told %q, want %q", got, want)
	}
}

func notice(k textchan.NoticeKind) string { return textchan.Notice(k, "en") }
