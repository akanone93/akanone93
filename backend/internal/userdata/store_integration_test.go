// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata_test

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
)

// rig is a store as the suite uses it: two apps, the first of them with two
// environments.
type rig struct {
	organization, app, second          string
	production, development, elsewhere string

	open    func(userdata.Scope) (textrt.Store, error)
	tick    func(time.Duration)
	tighten func(*testing.T, limits.Key, int64)
}

func (r *rig) in(t *testing.T, app, environment, user string) textrt.Store {
	t.Helper()
	s, err := r.open(userdata.Scope{Organization: r.organization, App: app, Environment: environment, User: user})
	if err != nil {
		t.Fatal(err)
	}
	return s
}

// of returns the records of a person in the production environment.
func (r *rig) of(t *testing.T, user string) textrt.Store {
	t.Helper()
	return r.in(t, r.app, r.production, user)
}

// everyStore runs a test for the store Plux hosts and for that of an
// institution. One suite holds for both, so that a page does not notice
// where its data is.
func everyStore(t *testing.T, test func(*testing.T, *rig)) {
	t.Helper()
	t.Run("hosted by Plux", func(t *testing.T) {
		t.Parallel()
		w := newWorld(t)
		test(t, &rig{
			organization: w.Org, app: w.App, second: w.second,
			production: w.envs[w.App], development: w.Envs["development"], elsewhere: w.envs[w.second],
			open: w.store.For, tick: func(d time.Duration) { w.Now = w.Now.Add(d) }, tighten: w.tighten,
		})
	})
	for name, o := range map[string]delegatetest.Options{"kept by the institution": {}, "kept by one with small pages": {PageRecords: 2}} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			test(t, newInstitution(t, o).rig())
		})
	}
	t.Run("kept by a Plux Function", func(t *testing.T) {
		t.Parallel()
		i := newInstitution(t, delegatetest.Options{})
		i.transport = function(i.server)
		test(t, i.rig())
	})
}

// Verifies: CHN-016, CHN-017.
// A record is read as it was written, a collection is listed in the order of
// the keys and by page, and a deleted record is gone.
func TestStore_RoundTrip_CHN_017(t *testing.T) {
	t.Parallel()
	everyStore(t, testRoundTrip)
}

func testRoundTrip(t *testing.T, w *rig) {
	s := w.of(t, anna)
	if r := get(t, s, notes, "a"); r.Version != 0 || r.Key != "" || r.Value != nil {
		t.Errorf("a record that is not there is %+v", r)
	}
	if err := s.Delete(context.Background(), notes, "a", 7); err != nil {
		t.Errorf("deleting what is not there: %v", err)
	}
	for _, key := range []string{"b", "ä", "a", "c", ""} {
		put(t, s, key, fmt.Sprintf(`{"of":%q,"html":"<b>"}`, key), 0)
	}
	r := get(t, s, notes, "ä")
	if r.Key != "ä" || string(r.Value) != `{"of":"ä","html":"<b>"}` || r.Version == 0 {
		t.Errorf("the record is %+v", r)
	}
	if v := put(t, s, "a", `2`, get(t, s, notes, "a").Version); v == 0 || get(t, s, notes, "a").Version != v {
		t.Error("the version Put returned is not the stored one")
	}
	for _, tc := range []struct {
		after string
		limit int
		want  string
	}{{"", 10, " a b c ä"}, {"", 2, " a"}, {"a", 2, "b c"}, {"c", 10, "ä"}, {"ä", 10, ""}, {"", 0, ""}} {
		if got := keys(t, s, tc.after, tc.limit); got != tc.want {
			t.Errorf("after %q, at most %d: %q, want %q", tc.after, tc.limit, got, tc.want)
		}
	}
	if err := s.Delete(context.Background(), notes, "b", get(t, s, notes, "b").Version); err != nil {
		t.Fatal(err)
	}
	if got := keys(t, s, "", 10); got != " a c ä" {
		t.Errorf("after a delete the keys are %q", got)
	}
	_, err := s.Put(context.Background(), notes, textrt.Record{Key: "x", Value: json.RawMessage(`{`)})
	wantCode(t, err, plxerr.InvalidFormat)
}

// Verifies: CHN-016, CHN-017, CHN-018.
// The records belong to one person, app, environment and collection, and
// follow the person's identity.
func TestStore_Isolation_CHN_018(t *testing.T) {
	t.Parallel()
	everyStore(t, testIsolation)
}

func testIsolation(t *testing.T, w *rig) {
	put(t, w.of(t, anna), "k", `"mine"`, 0)
	for name, s := range map[string]textrt.Store{
		"another person":      w.of(t, ben),
		"another app":         w.in(t, w.second, w.elsewhere, anna),
		"another environment": w.in(t, w.app, w.development, anna),
	} {
		if r := get(t, s, notes, "k"); r.Version != 0 {
			t.Errorf("%s reads the record", name)
		}
		if got := keys(t, s, "", 10); got != "" {
			t.Errorf("%s lists %q", name, got)
		}
		put(t, s, "k", `"other"`, 0)
	}
	same := w.of(t, anna)
	if r := get(t, same, "airtime/notes", "k"); r.Version != 0 {
		t.Error("another plugin reads the record")
	}
	if r := get(t, same, notes, "k"); string(r.Value) != `"mine"` {
		t.Errorf("the person's record is %s", r.Value)
	}
	if _, err := w.open(userdata.Scope{Organization: w.organization, App: w.app, Environment: w.production}); err == nil {
		t.Error("there is a store for a person who is not identified")
	}
}

// Verifies: CHN-031.
// A write that names another version than the stored one is refused, also
// when the record was deleted and made again, and of many writers who read
// the same version one wins.
func TestStore_Conflicts_CHN_031(t *testing.T) {
	t.Parallel()
	everyStore(t, testConflicts)
}

func testConflicts(t *testing.T, w *rig) {
	ctx := context.Background()
	s := w.of(t, anna)
	first := put(t, s, "k", `1`, 0)
	second := put(t, s, "k", `2`, first)
	for name, version := range map[string]int64{"a new record": 0, "an old version": first, "a version that never was": second + 1} {
		_, err := s.Put(ctx, notes, textrt.Record{Key: "k", Value: json.RawMessage(`3`), Version: version})
		if got, _ := plxerr.CodeOf(err); got != plxerr.UserDataConflict {
			t.Errorf("%s: %v", name, err)
		}
		wantCode(t, s.Delete(ctx, notes, "k", version), plxerr.UserDataConflict)
	}
	if err := s.Delete(ctx, notes, "k", second); err != nil {
		t.Fatal(err)
	}
	_, err := s.Put(ctx, notes, textrt.Record{Key: "k", Value: json.RawMessage(`3`), Version: second})
	wantCode(t, err, plxerr.UserDataConflict)
	w.tick(time.Second)
	again := put(t, s, "k", `3`, 0)
	if again == first || again == second {
		t.Error("a record that was made again has a version somebody may have read")
	}

	won, codes := race(func(i int) error {
		_, err := w.of(t, anna).Put(ctx, notes, textrt.Record{Key: "k", Value: json.RawMessage(fmt.Sprint(i)), Version: again})
		return err //nolint:wrapcheck // a test
	})
	if won != 1 || codes[plxerr.UserDataConflict] != writers-1 {
		t.Errorf("%d writers won, the others got %v", won, codes)
	}
	won, codes = race(func(int) error {
		_, err := w.of(t, anna).Put(ctx, notes, textrt.Record{Key: "new", Value: json.RawMessage(`0`)})
		return err //nolint:wrapcheck // a test
	})
	if won != 1 || codes[plxerr.UserDataConflict] != writers-1 {
		t.Errorf("%d writers made the record, the others got %v", won, codes)
	}
}

// Verifies: CHN-016, CHN-017.
// No store takes a record over userData.recordBytes, and the refusal does not
// repeat what was in it.
func TestStore_RecordSize_CHN_017(t *testing.T) {
	t.Parallel()
	everyStore(t, func(t *testing.T, w *rig) {
		w.tighten(t, limits.UserDataRecordBytes, 100)
		s := w.of(t, anna)
		put(t, s, "k", `"`+strings.Repeat("x", 97)+`"`, 0)
		_, err := s.Put(context.Background(), notes, textrt.Record{Key: "l", Value: json.RawMessage(`"` + strings.Repeat("x", 98) + `"`)})
		wantCode(t, err, plxerr.UserDataQuotaExceeded)
		if strings.Contains(fmt.Sprint(err), "xx") {
			t.Error("the error holds the record")
		}
		if got := keys(t, s, "", 5); got != "k" {
			t.Errorf("the store holds %q", got)
		}
	})
}
