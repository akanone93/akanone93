// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textmeter

import (
	"context"
	"errors"
	"testing"
	"time"
)

// failingIDs makes no identifier while broken.
type failingIDs struct {
	seq
	broken bool
}

func (f *failingIDs) New() (string, error) {
	if f.broken {
		return "", errors.New("no entropy")
	}
	return f.seq.New()
}

// recorded keeps the organisation of each write and tells of it.
type recorded struct {
	fail  error
	calls chan []Row
}

func (r *recorded) Add(_ context.Context, _, _ string, rows []Row) error {
	r.calls <- rows
	return r.fail
}

func TestNewNeedsItsParts(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		store Store
		ids   IDs
		now   func() time.Time
	}{
		"no store": {nil, &seq{}, time.Now},
		"no ids":   {&memory{}, nil, time.Now},
		"no clock": {&memory{}, &seq{}, nil},
	} {
		if m, err := New(c.store, c.ids, c.now); err == nil || m != nil {
			t.Errorf("%s: accepted", name)
		}
	}
}

// Verifies: CHN-030.
//
// A day is a day of UTC, and counts that got no batch identifier are kept.
func TestCountsAreKeptByUTCDayUntilWritten_CHN_030(t *testing.T) {
	t.Parallel()
	ids := &failingIDs{broken: true}
	store := &recorded{calls: make(chan []Row, 1)}
	east := time.FixedZone("east", 3*60*60)
	m, err := New(store, ids, func() time.Time { return time.Date(2026, 1, 2, 1, 0, 0, 0, east) })
	if err != nil {
		t.Fatal(err)
	}
	m.Count(Key{Organization: "o"}, Counts{Sessions: 1})

	if err := m.Flush(t.Context()); err == nil {
		t.Fatal("a flush without an identifier succeeded")
	}
	if len(store.calls) != 0 {
		t.Fatal("counts were written without an identifier")
	}
	ids.broken = false
	if err := m.Flush(t.Context()); err != nil {
		t.Fatal(err)
	}

	rows := <-store.calls
	if len(rows) != 1 || rows[0].Sessions != 1 || !rows[0].Day.Equal(time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC)) {
		t.Errorf("wrote %+v", rows)
	}
}

// Verifies: CHN-030.
//
// Run writes on its interval and once more when it ends, and says what failed.
func TestRunFlushesAndReportsFailures_CHN_030(t *testing.T) {
	t.Parallel()
	for name, interval := range map[string]time.Duration{"on the interval": time.Millisecond, "on shutdown": time.Hour} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			broken := errors.New("no database")
			store := &recorded{fail: broken, calls: make(chan []Row, 1)}
			m, err := New(store, &seq{}, time.Now)
			if err != nil {
				t.Fatal(err)
			}
			m.Count(Key{Organization: "o"}, Counts{Pushes: 2})
			ctx, cancel := context.WithCancel(t.Context())
			defer cancel()
			failed := make(chan error, 1)
			done := make(chan struct{})

			go func() {
				defer close(done)
				m.Run(ctx, interval, func(err error) {
					select {
					case failed <- err:
					default:
					}
				})
			}()
			if interval == time.Hour {
				cancel()
			}
			rows := <-store.calls
			got := <-failed
			cancel()
			for running := true; running; {
				select {
				case <-store.calls:
				case <-done:
					running = false
				}
			}

			if len(rows) != 1 || rows[0].Pushes != 2 || !errors.Is(got, broken) {
				t.Errorf("wrote %+v and reported %v", rows, got)
			}
		})
	}
}
