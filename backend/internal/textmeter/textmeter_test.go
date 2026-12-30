// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textmeter

import (
	"context"
	"errors"
	"strconv"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

type seq struct{ n atomic.Int64 }

func (s *seq) New() (string, error) { return strconv.FormatInt(s.n.Add(1), 10), nil }

// memory adds a batch once, and can lose the answer of a write it did.
type memory struct {
	mu    sync.Mutex
	seen  map[string]bool
	total map[Key]Counts
	lose  int
}

func (m *memory) Add(_ context.Context, org, id string, rows []Row) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	if !m.seen[org+id] {
		m.seen[org+id] = true
		for _, r := range rows {
			m.total[r.Key] = m.total[r.Key].add(r.Counts)
		}
	}
	if m.lose > 0 {
		m.lose--
		return errors.New("the answer was lost")
	}
	return nil
}

// Verifies: CHN-030.
func TestMeterCountsOnceUnderConcurrency_CHN_030(t *testing.T) {
	t.Parallel()
	store := &memory{seen: map[string]bool{}, total: map[Key]Counts{}, lose: 3}
	m, err := New(store, &seq{}, func() time.Time { return time.Date(2026, 1, 2, 3, 0, 0, 0, time.UTC) })
	if err != nil {
		t.Fatal(err)
	}
	keys := []Key{{"o1", "a", "e", "ussd"}, {"o2", "b", "e", "ussd"}}
	var wg sync.WaitGroup
	for i := range 40 {
		wg.Add(1)
		go func() {
			defer wg.Done()
			for range 100 {
				m.Count(keys[i%2], Counts{Sessions: 1, Screens: 2, Pushes: 3, Segments: 4})
			}
			_ = m.Flush(context.Background()) // some answers are lost
		}()
	}
	wg.Wait()
	for range 4 {
		_ = m.Flush(context.Background())
	}
	for _, k := range keys {
		if got, want := store.total[k], (Counts{2000, 4000, 6000, 8000}); got != want {
			t.Errorf("%s: counted %+v, want %+v", k.Organization, got, want)
		}
	}
}
