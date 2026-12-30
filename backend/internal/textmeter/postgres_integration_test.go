// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textmeter_test

import (
	"slices"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textmeter"
)

var (
	first  = time.Date(2026, 3, 1, 0, 0, 0, 0, time.UTC)
	second = first.AddDate(0, 0, 1)
)

type world struct {
	*governancetest.World
	now   time.Time
	store *textmeter.Postgres
}

func newWorld(t *testing.T) *world {
	t.Helper()
	w := &world{World: governancetest.New(t)}
	// Long before the database's clock, so that no batch is old yet.
	w.now = time.Date(2000, 1, 1, 0, 0, 0, 0, time.UTC)
	w.store = textmeter.NewPostgres(w.DB, func() time.Time { return w.now })
	return w
}

func (w *world) row(environment string, day time.Time, c textmeter.Counts) textmeter.Row {
	return textmeter.Row{
		Key: textmeter.Key{Organization: w.Org, App: w.App, Environment: w.Envs[environment], Channel: "ussd"},
		Day: day, Counts: c,
	}
}

func (w *world) add(t *testing.T, batch string, rows ...textmeter.Row) {
	t.Helper()
	if err := w.store.Add(t.Context(), w.Org, batch, rows); err != nil {
		t.Fatal(err)
	}
}

func (w *world) usage(t *testing.T, app string, from, to time.Time) []textmeter.Row {
	t.Helper()
	rows, err := w.store.Usage(t.Context(), w.Owner, app, from, to, 10)
	if err != nil {
		t.Fatal(err)
	}
	return rows
}

// named is a row as Usage returns it: the environment by its key.
func (w *world) named(environment string, day time.Time, c textmeter.Counts) textmeter.Row {
	r := w.row(environment, day, c)
	r.Environment = environment
	return r
}

// Verifies: CHN-030.
//
// Batches add up per environment and day, and a batch sent again is added once.
func TestBatchesAddUpOnce_CHN_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	batch := w.NewID(t)

	w.add(t, batch, w.row("production", first, textmeter.Counts{Sessions: 1, Screens: 2, Pushes: 3, Segments: 4}))
	w.add(t, batch, w.row("production", first, textmeter.Counts{Sessions: 1, Screens: 2, Pushes: 3, Segments: 4}))
	w.add(t, w.NewID(t),
		w.row("production", first, textmeter.Counts{Sessions: 10, Screens: 20, Pushes: 30, Segments: 40}),
		w.row("production", second, textmeter.Counts{Screens: 5}),
		w.row("staging", second, textmeter.Counts{Sessions: 7}))

	got := w.usage(t, "", first, second)
	for i := range got {
		got[i].Day = got[i].Day.UTC()
	}
	want := []textmeter.Row{
		w.named("production", first, textmeter.Counts{Sessions: 11, Screens: 22, Pushes: 33, Segments: 44}),
		w.named("production", second, textmeter.Counts{Screens: 5}),
		w.named("staging", second, textmeter.Counts{Sessions: 7}),
	}
	if !slices.Equal(got, want) {
		t.Errorf("usage is %+v, want %+v", got, want)
	}
	if got := w.usage(t, w.App, second, second); len(got) != 2 {
		t.Errorf("one day of the app has %d rows, want 2", len(got))
	}
	if got := w.usage(t, w.NewID(t), first, second); len(got) != 0 {
		t.Errorf("another app has %+v", got)
	}
}

// A batch identifier is forgotten after a week, so that the table stays small.
func TestOldBatchIdentifiersAreForgotten(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	batch := w.NewID(t)
	row := w.row("production", first, textmeter.Counts{Sessions: 1})
	w.add(t, batch, row)

	w.now = time.Date(2100, 1, 1, 0, 0, 0, 0, time.UTC)
	w.add(t, w.NewID(t)) // Writing purges what is older than a week.
	w.add(t, batch, row)

	if got := w.usage(t, w.App, first, first); len(got) != 1 || got[0].Sessions != 2 {
		t.Errorf("usage is %+v", got)
	}
}

// Verifies: CHN-030.
//
// A batch that is refused leaves nothing behind, not even its identifier.
func TestRefusedBatchCanBeSentAgain_CHN_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	good := w.row("production", first, textmeter.Counts{Sessions: 1})
	badApp, badEnv := good, good
	badApp.App, badEnv.Environment = "demo", "production"
	batch := w.NewID(t)

	for name, c := range map[string]struct {
		organization, batch string
		rows                []textmeter.Row
	}{
		"organisation": {"acme", batch, []textmeter.Row{good}},
		"batch":        {w.Org, "one", []textmeter.Row{good}},
		"app":          {w.Org, batch, []textmeter.Row{good, badApp}},
		"environment":  {w.Org, batch, []textmeter.Row{good, badEnv}},
	} {
		err := w.store.Add(t.Context(), c.organization, c.batch, c.rows)
		if code, _ := plxerr.CodeOf(err); code != plxerr.InvalidFormat {
			t.Errorf("%s: %v, want an invalid format", name, err)
		}
	}
	if got := w.usage(t, "", first, first); len(got) != 0 {
		t.Fatalf("a refused batch left %+v", got)
	}
	w.add(t, batch, good)
	if got := w.usage(t, "", first, first); len(got) != 1 || got[0].Sessions != 1 {
		t.Errorf("usage is %+v", got)
	}
}

// Verifies: CHN-030.
//
// Usage is refused without the permission, for a bad range and past the limit,
// and another organisation neither reads nor changes it.
func TestUsageIsRefused_CHN_030(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.add(t, w.NewID(t),
		w.row("production", first, textmeter.Counts{Sessions: 1}),
		w.row("production", second, textmeter.Counts{Sessions: 1}))
	nobody := w.Owner
	nobody.Permissions, nobody.AppPermissions, nobody.EnvPermissions = nil, nil, nil
	badOrg := w.Owner
	badOrg.OrganizationID = "acme"

	for name, c := range map[string]struct {
		who      auth.Principal
		app      string
		from, to time.Time
		limit    int
		want     plxerr.Code
	}{
		"no permission":        {nobody, "", first, second, 10, plxerr.PermissionDenied},
		"no permission on app": {nobody, w.App, first, second, 10, plxerr.PermissionDenied},
		"no organisation":      {auth.Principal{}, "", first, second, 10, plxerr.AuthenticationRequired},
		"app is not an id":     {w.Owner, "demo", first, second, 10, plxerr.InvalidFormat},
		"bad organisation":     {badOrg, "", first, second, 10, plxerr.InvalidFormat},
		"range ends before":    {w.Owner, "", second, first, 10, plxerr.InvalidFormat},
		"more rows than limit": {w.Owner, "", first, second, 1, plxerr.LimitExceeded},
	} {
		rows, err := w.store.Usage(t.Context(), c.who, c.app, c.from, c.to, c.limit)
		if code, _ := plxerr.CodeOf(err); code != c.want || rows != nil {
			t.Errorf("%s: %d rows, %v, want %v", name, len(rows), err, c.want)
		}
	}
	if rows, err := w.store.Usage(t.Context(), w.Owner, "", first, second, 2); err != nil || len(rows) != 2 {
		t.Errorf("at the limit: %d rows, %v", len(rows), err)
	}

	other := w.Owner
	other.OrganizationID = w.NewID(t)
	if rows, err := w.store.Usage(t.Context(), other, "", first, second, 10); err != nil || len(rows) != 0 {
		t.Errorf("another organisation reads %d rows, %v", len(rows), err)
	}
	if err := w.store.Add(t.Context(), other.OrganizationID, w.NewID(t), []textmeter.Row{w.row("production", first, textmeter.Counts{Sessions: 100})}); err == nil {
		t.Error("another organisation added to the counts")
	}
	if got := w.usage(t, "", first, first); len(got) != 1 || got[0].Sessions != 1 {
		t.Errorf("usage is %+v", got)
	}
}
