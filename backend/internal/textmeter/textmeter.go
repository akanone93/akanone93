// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package textmeter meters the text channels: sessions, screens, push prompts
// and SMS segments per organisation, app, environment, channel and UTC day
// (CHN-030).
//
// Counts are added up in memory and written in batches, so counting never
// waits for the database. Every batch has an identifier that is stored in the
// same transaction as its counts, so a batch that is sent again after a lost
// answer is added once. What a process has counted and not yet written is lost
// when it crashes; that is at most one flush interval, and a clean shutdown
// loses nothing because Run flushes before it returns. Nothing is counted
// twice.
package textmeter

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"slices"
	"sync"
	"time"
)

// Key says what counts are about.
type Key struct {
	Organization, App, Environment, Channel string
}

// Counts are what was metered.
type Counts struct {
	Sessions, Screens, Pushes, Segments int64
}

func (c Counts) add(o Counts) Counts {
	return Counts{c.Sessions + o.Sessions, c.Screens + o.Screens, c.Pushes + o.Pushes, c.Segments + o.Segments}
}

// Row is the counts of a key on a day.
type Row struct {
	Key
	// Day is the start of the day in UTC.
	Day time.Time
	Counts
}

// Store adds a batch of rows of one organisation. Adding the batch of an
// identifier that was added before does nothing.
type Store interface {
	Add(ctx context.Context, organization, batch string, rows []Row) error
}

// IDs makes the identifiers of batches.
type IDs interface{ New() (string, error) }

type cell struct {
	Key
	day time.Time
}

type batch struct {
	organization, id string
	rows             []Row
}

// Meter collects counts and writes them.
type Meter struct {
	store Store
	ids   IDs
	now   func() time.Time

	mu    sync.Mutex
	cells map[cell]Counts

	// flushing lets one flush run at a time; pending are the batches that
	// were not confirmed yet, which keep their identifiers.
	flushing sync.Mutex
	pending  []batch
}

// New returns a meter.
func New(store Store, ids IDs, now func() time.Time) (*Meter, error) {
	if store == nil || ids == nil || now == nil {
		return nil, errors.New("textmeter: a store, identifiers and a clock are required")
	}
	return &Meter{store: store, ids: ids, now: now, cells: map[cell]Counts{}}, nil
}

// Count adds to the counts of today.
func (m *Meter) Count(k Key, c Counts) {
	day := m.now().UTC().Truncate(24 * time.Hour)
	m.mu.Lock()
	defer m.mu.Unlock()
	m.cells[cell{k, day}] = m.cells[cell{k, day}].add(c)
}

// take moves the counts so far into one batch per organisation.
func (m *Meter) take() error {
	m.mu.Lock()
	defer m.mu.Unlock()
	orgs := map[string][]Row{}
	for c, n := range m.cells {
		orgs[c.Organization] = append(orgs[c.Organization], Row{Key: c.Key, Day: c.day, Counts: n})
	}
	for org, rows := range orgs {
		id, err := m.ids.New()
		if err != nil {
			return fmt.Errorf("textmeter: identify a batch: %w", err)
		}
		// One order everywhere, so that two processes cannot deadlock.
		slices.SortFunc(rows, func(a, b Row) int {
			return cmp.Or(cmp.Compare(a.App, b.App), cmp.Compare(a.Environment, b.Environment),
				cmp.Compare(a.Channel, b.Channel), a.Day.Compare(b.Day))
		})
		m.pending = append(m.pending, batch{organization: org, id: id, rows: rows})
		for _, r := range rows {
			delete(m.cells, cell{r.Key, r.Day})
		}
	}
	return nil
}

// Flush writes what was counted. A batch that fails is kept for the next call.
func (m *Meter) Flush(ctx context.Context) error {
	m.flushing.Lock()
	defer m.flushing.Unlock()
	first := m.take()
	var left []batch
	for _, b := range m.pending {
		if err := m.store.Add(ctx, b.organization, b.id, b.rows); err != nil {
			left = append(left, b)
			first = cmp.Or(first, fmt.Errorf("textmeter: write the counts: %w", err))
		}
	}
	m.pending = left
	return first //nolint:wrapcheck // wrapped where it was made
}

// Run flushes every interval until ctx ends, and once more then. failed is
// told of each flush that did not succeed.
func (m *Meter) Run(ctx context.Context, interval time.Duration, failed func(error)) {
	tick := time.NewTicker(interval)
	defer tick.Stop()
	flush := func(ctx context.Context) {
		if err := m.Flush(ctx); err != nil && failed != nil {
			failed(err)
		}
	}
	for {
		select {
		case <-tick.C:
			flush(ctx)
		case <-ctx.Done():
			last, cancel := context.WithTimeout(context.WithoutCancel(ctx), interval)
			defer cancel()
			flush(last)
			return
		}
	}
}
