// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package profiles_test

import (
	"bytes"
	"context"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/ussd/profiles"
)

const customer = "customer-anna-4711"

// ring has one data key for every app.
type ring struct{ id string }

func (r ring) UserDataKey(context.Context, string, string) (key []byte, id string, err error) {
	return bytes.Repeat([]byte{3}, 32), r.id, nil
}

type world struct {
	*governancetest.World
	now   time.Time
	ring  ring
	store *profiles.Store
}

func newWorld(t *testing.T) *world {
	t.Helper()
	w := &world{World: governancetest.New(t)}
	w.now, w.ring = w.Now, ring{id: w.NewID(t)}
	store, err := profiles.New(w.DB, w.ring, func() time.Time { return w.now })
	if err != nil {
		t.Fatal(err)
	}
	w.store = store
	return w
}

// person is somebody by one digit, who uses the app in an environment.
func (w *world) person(digit, environment string) profiles.Scope {
	return profiles.Scope{
		Organization: w.Org, App: w.App, Environment: w.Envs[environment], Channel: "ussd", Person: strings.Repeat(digit, 64),
	}
}

func (w *world) save(t *testing.T, at profiles.Scope, p textrt.Profile) {
	t.Helper()
	if err := w.store.Save(t.Context(), at, p); err != nil {
		t.Fatal(err)
	}
}

func (w *world) wants(t *testing.T, at profiles.Scope, want textrt.Profile) {
	t.Helper()
	got, err := w.store.Load(t.Context(), at)
	if err != nil || got != want {
		t.Errorf("the profile is %+v (%v), want %+v", got, err, want)
	}
}

// Verifies: USSD-018, CHN-021.
//
// A choice is kept for the person, in one environment of the app, and can be
// changed.
func TestAChoiceIsKept_USSD_018(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	anna, ben := w.person("a", "production"), w.person("b", "production")
	w.wants(t, anna, textrt.Profile{})
	w.save(t, anna, textrt.Profile{Locale: "am", Consent: textrt.ConsentGranted})
	w.wants(t, anna, textrt.Profile{Locale: "am", Consent: textrt.ConsentGranted})
	w.save(t, anna, textrt.Profile{Locale: "en", Consent: textrt.ConsentRefused})
	w.wants(t, anna, textrt.Profile{Locale: "en", Consent: textrt.ConsentRefused})
	w.wants(t, ben, textrt.Profile{})
	w.wants(t, w.person("a", "staging"), textrt.Profile{})
}

// Verifies: CHN-021, SEC-162.
//
// A profile goes when its person has not used the app for the retention
// time. Using the app keeps it.
func TestUnusedProfilesAreRemoved_SEC_162(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	set := func(context.Context, pgx.Tx, string, string) (limits.Set, error) { return limits.Defaults(), nil }
	days := int(limits.Defaults().Get(limits.UserDataRetentionDays))
	anna, ben := w.person("a", "production"), w.person("b", "production")
	chosen := textrt.Profile{Locale: "en"}
	w.save(t, anna, chosen)
	w.save(t, ben, chosen)
	purge := func(want int64) {
		t.Helper()
		n, err := profiles.Purge(t.Context(), w.DB, set, w.Org, w.now)
		if err != nil || n != want {
			t.Errorf("%d profiles were removed (%v), want %d", n, err, want)
		}
	}
	w.now = w.now.AddDate(0, 0, days-1)
	w.wants(t, anna, chosen)
	purge(0)
	w.now = w.now.AddDate(0, 0, 2)
	purge(1)
	w.wants(t, anna, chosen)
	w.wants(t, ben, textrt.Profile{})
}

// Verifies: SEC-162, USSD-038.
//
// A request that names the institution's identity finds the profile, and one
// that names the number does. The table has neither in clear.
func TestASubjectIsFound_SEC_162(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	anna, ben := w.person("a", "production"), w.person("b", "staging")
	anna.User = customer
	w.save(t, anna, textrt.Profile{Locale: "en"})
	anna.User = "" // The institution did not answer this time.
	w.save(t, anna, textrt.Profile{Locale: "am"})
	w.save(t, ben, textrt.Profile{Locale: "en"})
	key, id, _ := w.ring.UserDataKey(t.Context(), w.Org, w.App)
	hash, err := userdata.PersonHash(userdata.Key{ID: id, Secret: key}, w.App, customer)
	if err != nil {
		t.Fatal(err)
	}
	if err := w.DB.InTx(t.Context(), storage.Tenant{OrganizationID: w.Org}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		subject := profiles.Subject{UserHashes: [][]byte{hash}}
		held, err := profiles.Export(ctx, q, w.Org, w.App, subject, 10)
		if err != nil || len(held) != 1 || held[0].Locale != "am" || held[0].EnvironmentID != anna.Environment {
			t.Errorf("the export has %+v (%v)", held, err)
		}
		for _, x := range []struct {
			who  profiles.Subject
			want int64
		}{{profiles.Subject{}, 0}, {subject, 1}, {subject, 0}, {profiles.Subject{NumberHashes: []string{ben.Person}}, 1}} {
			if n, err := profiles.Erase(ctx, q, w.Org, w.App, x.who); err != nil || n != x.want {
				t.Errorf("%d profiles were erased (%v), want %d", n, err, x.want)
			}
		}
		return nil
	}); err != nil {
		t.Fatal(err)
	}
	w.wants(t, anna, textrt.Profile{})
}
