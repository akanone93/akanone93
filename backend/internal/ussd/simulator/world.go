// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package simulator

import (
	"context"
	"encoding/json"
	"maps"
	"slices"
	"strconv"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// world is everything outside a simulated session: the person and what a
// real host would reach for them. It knows no address, key or credential, so
// that nothing can leave the process (STU-135).
type world struct {
	now func() time.Time

	mu      sync.Mutex
	ids     int
	profile textrt.Profile
	records map[string]map[string]textrt.Record
}

var (
	_ textrt.Host         = (*world)(nil)
	_ textrt.ProfileHost  = (*world)(nil)
	_ textrt.ProfileStore = (*world)(nil)
	_ textrt.MockHost     = (*world)(nil)
	_ textrt.Store        = (*world)(nil)
)

func newWorld(now func() time.Time) *world {
	return &world{now: now, records: map[string]map[string]textrt.Record{}}
}

// clone is a world that goes its own way from here on.
func (w *world) clone() *world {
	w.mu.Lock()
	defer w.mu.Unlock()
	out := &world{now: w.now, ids: w.ids, profile: w.profile, records: make(map[string]map[string]textrt.Record, len(w.records))}
	for name, records := range w.records {
		out.records[name] = maps.Clone(records)
	}
	return out
}

// Mocked makes every data source show its design-time value.
func (*world) Mocked() {}

// Call refuses: a session on mocks asks for nothing, and what still does must
// not reach a customer.
func (*world) Call(context.Context, textrt.Call) (textrt.Response, error) {
	return textrt.Response{}, plxerr.New(plxerr.DataSourceUnavailable, "the simulator calls no API")
}

// Invoke refuses: a function has no design-time output.
func (*world) Invoke(context.Context, textrt.Invocation) (json.RawMessage, error) {
	return nil, plxerr.New(plxerr.FunctionNotFound, "the simulator runs no functions")
}

// Store is the person's data, kept in memory.
func (w *world) Store() textrt.Store { return w }

// SendSMS succeeds and sends nothing.
func (*world) SendSMS(context.Context, textrt.TemplateSMS) error { return nil }

// VerifyPIN takes every PIN for the right one.
func (*world) VerifyPIN(context.Context, string) (textrt.Identity, error) {
	return textrt.Identity{Authenticated: true}, nil
}

// Approve takes every PIN for the right one.
func (*world) Approve(context.Context, textrt.Transaction, string) (textrt.Approval, error) {
	return textrt.Approval{ChallengeID: "simulated"}, nil
}

// Emit drops the event: a preview is no use of the app.
func (*world) Emit(context.Context, textrt.Event) {}

// Now is the session's clock.
func (w *world) Now() time.Time { return w.now() }

// NewID counts, so that a session plays the same way each time.
func (w *world) NewID() string {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.ids++
	return "simulated-" + strconv.Itoa(w.ids)
}

// Profile is what the person chose.
func (w *world) Profile() textrt.ProfileStore { return w }

// Load returns the person's choices.
func (w *world) Load(context.Context) (textrt.Profile, error) {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.profile, nil
}

// Save keeps the person's choices.
func (w *world) Save(_ context.Context, p textrt.Profile) error {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.profile = p
	return nil
}

// Get returns a record.
func (w *world) Get(_ context.Context, collection, key string) (textrt.Record, error) {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.records[collection][key], nil
}

// Put writes a record if its version is still the one that was read.
func (w *world) Put(_ context.Context, collection string, r textrt.Record) (int64, error) {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.records[collection][r.Key].Version != r.Version {
		return 0, plxerr.New(plxerr.UserDataConflict, "the record was changed meanwhile")
	}
	if w.records[collection] == nil {
		w.records[collection] = map[string]textrt.Record{}
	}
	r.Version++
	w.records[collection][r.Key] = r
	return r.Version, nil
}

// Delete removes a record under the same condition.
func (w *world) Delete(_ context.Context, collection, key string, version int64) error {
	w.mu.Lock()
	defer w.mu.Unlock()
	r, ok := w.records[collection][key]
	if ok && r.Version != version {
		return plxerr.New(plxerr.UserDataConflict, "the record was changed meanwhile")
	}
	delete(w.records[collection], key)
	return nil
}

// List returns the records after a key, in the order of their keys.
func (w *world) List(_ context.Context, collection, after string, limit int) ([]textrt.Record, error) {
	w.mu.Lock()
	defer w.mu.Unlock()
	var out []textrt.Record
	for _, key := range slices.Sorted(maps.Keys(w.records[collection])) {
		if key > after && len(out) < limit {
			out = append(out, w.records[collection][key])
		}
	}
	return out, nil
}
