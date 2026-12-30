// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package profiles_test

import (
	"context"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/ussd/profiles"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
)

var errNoKey = errors.New("the key service is down")

// keys answers with what it holds.
type keys struct {
	secret []byte
	id     string
	err    error
}

func (k keys) UserDataKey(context.Context, string, string) (key []byte, id string, err error) {
	return k.secret, k.id, k.err
}

func defaults(context.Context, pgx.Tx, string, string) (limits.Set, error) {
	return limits.Defaults(), nil
}

func (w *world) queries(t *testing.T, organization string, f func(context.Context, *dbgen.Queries) error) {
	t.Helper()
	err := w.DB.InTx(t.Context(), storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		return f(ctx, dbgen.New(tx))
	})
	if err != nil {
		t.Fatal(err)
	}
}

func (w *world) userHash(t *testing.T, user string) []byte {
	t.Helper()
	key, id, _ := w.ring.UserDataKey(t.Context(), w.Org, w.App)
	hash, err := userdata.PersonHash(userdata.Key{ID: id, Secret: key}, w.App, user)
	if err != nil {
		t.Fatal(err)
	}
	return hash
}

func TestNewNeedsADatabaseAndKeys(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	if _, err := profiles.New(nil, w.ring, nil); err == nil {
		t.Error("a store without a database was made")
	}
	if _, err := profiles.New(w.DB, nil, nil); err == nil {
		t.Error("a store without keys was made")
	}
	store, err := profiles.New(w.DB, w.ring, nil)
	if err != nil {
		t.Fatal(err)
	}
	at := w.person("a", "production")
	if err := store.Save(t.Context(), at, textrt.Profile{Locale: "en"}); err != nil {
		t.Fatal(err)
	}
	var updated time.Time
	w.queries(t, w.Org, func(ctx context.Context, q *dbgen.Queries) error {
		held, err := profiles.Export(ctx, q, w.Org, w.App, profiles.Subject{NumberHashes: []string{at.Person}}, 10)
		if len(held) == 1 {
			updated = held[0].UpdatedAt
		}
		return err
	})
	// Without a clock the store stamps the time of day.
	if time.Since(updated).Abs() > time.Hour {
		t.Errorf("the profile was stamped %s", updated)
	}
}

// Verifies: SEC-092.
func TestAScopeNeverShowsThePerson_SEC_092(t *testing.T) {
	t.Parallel()
	at := profiles.Scope{Person: strings.Repeat("a", 64), User: customer}
	for _, format := range []string{"%v", "%+v", "%#v", "%s"} {
		if got := fmt.Sprintf(format, at); got != "the profile of a person" {
			t.Errorf("%s shows %q", format, got)
		}
	}
}

// Verifies: USSD-018, CHN-021.
//
// A profile with a language or an answer that cannot be is refused and the
// earlier choice stays.
func TestAnImpossibleChoiceIsRefused_USSD_018(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	at := w.person("a", "production")
	chosen := textrt.Profile{Locale: "am", Consent: textrt.ConsentGranted}
	w.save(t, at, chosen)
	for name, next := range map[string]textrt.Profile{
		"language with spaces": {Locale: "not a language", Consent: textrt.ConsentGranted},
		"language too long":    {Locale: strings.Repeat("a", 36), Consent: textrt.ConsentGranted},
		"unknown answer":       {Locale: "am", Consent: "maybe"},
	} {
		if err := w.store.Save(t.Context(), at, next); err == nil {
			t.Errorf("%s was kept", name)
		}
	}
	clear := at
	clear.Person = "+251911234567"
	if err := w.store.Save(t.Context(), clear, chosen); err == nil {
		t.Error("a number in clear was kept as a person")
	}
	w.wants(t, at, chosen)
}

func TestAScopeOfNowhereIsRefused(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	for name, change := range map[string]func(*profiles.Scope){
		"organisation": func(s *profiles.Scope) { s.Organization = "acme" },
		"app":          func(s *profiles.Scope) { s.App = "demo" },
		"environment":  func(s *profiles.Scope) { s.Environment = "production" },
	} {
		at := w.person("a", "production")
		change(&at)
		if got, err := w.store.Load(t.Context(), at); err == nil || got != (textrt.Profile{}) {
			t.Errorf("%s: loaded %+v (%v)", name, got, err)
		}
		if err := w.store.Save(t.Context(), at, textrt.Profile{}); err == nil {
			t.Errorf("%s: saved", name)
		}
		err := w.DB.InTx(t.Context(), storage.Tenant{OrganizationID: w.Org}, func(ctx context.Context, tx pgx.Tx) error {
			ok, err := (profiles.PushConsents{}).MayPush(ctx, tx, push.Scope{Organization: at.Organization, App: at.App, Environment: at.Environment}, at.Person)
			if ok {
				t.Errorf("%s: may be pushed to", name)
			}
			return err
		})
		if err == nil {
			t.Errorf("%s: asked for consent", name)
		}
	}
	w.queries(t, w.Org, func(ctx context.Context, q *dbgen.Queries) error {
		_, numbers := profiles.Numbers(ctx, q, w.Org, "demo", nil)
		_, export := profiles.Export(ctx, q, w.Org, "demo", profiles.Subject{}, 1)
		_, erase := profiles.Erase(ctx, q, "acme", w.App, profiles.Subject{})
		if numbers == nil || export == nil || erase == nil {
			t.Errorf("a request for nowhere was served: %v, %v, %v", numbers, export, erase)
		}
		return nil
	})
	if _, err := profiles.Purge(t.Context(), w.DB, defaults, "acme", w.now); err == nil {
		t.Error("purged nowhere")
	}
}

// Without the data key the identity of a person cannot be hidden, so nothing
// is written.
func TestNothingIsSavedWithoutAUsableKey(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	at := w.person("a", "production")
	at.User = customer
	for name, k := range map[string]keys{
		"no answer":   {err: errNoKey},
		"a short key": {secret: []byte("short"), id: w.ring.id},
	} {
		store, err := profiles.New(w.DB, k, w.Clock)
		if err != nil {
			t.Fatal(err)
		}
		err = store.Save(t.Context(), at, textrt.Profile{Locale: "en"})
		if err == nil || (k.err != nil && !errors.Is(err, errNoKey)) || strings.Contains(err.Error(), customer) {
			t.Errorf("%s: %v", name, err)
		}
	}
	w.wants(t, at, textrt.Profile{})
}

// Verifies: SEC-162, SEC-092.
//
// Numbers, export and erasure find a person by both hashes, within one app and
// organisation, and what is held never names them.
func TestARequestUsesBothHashes_SEC_162(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	known, unknown, other := w.person("a", "production"), w.person("b", "production"), w.person("c", "staging")
	known.User = customer
	w.save(t, known, textrt.Profile{Locale: "am", Consent: textrt.ConsentRefused})
	w.save(t, unknown, textrt.Profile{Locale: "en"})
	w.save(t, other, textrt.Profile{Locale: "en"})
	subject := profiles.Subject{UserHashes: [][]byte{w.userHash(t, customer)}, NumberHashes: []string{unknown.Person}}

	w.queries(t, w.Org, func(ctx context.Context, q *dbgen.Queries) error {
		numbers, err := profiles.Numbers(ctx, q, w.Org, w.App, subject.UserHashes)
		want, _ := hex.DecodeString(known.Person)
		if err != nil || len(numbers) != 1 || !slices.Equal(numbers[0], want) {
			t.Errorf("numbers %x (%v)", numbers, err)
		}
		held, err := profiles.Export(ctx, q, w.Org, w.App, subject, 10)
		if err != nil || len(held) != 2 {
			t.Fatalf("the export has %+v (%v)", held, err)
		}
		data, err := json.Marshal(held)
		if err != nil || strings.Contains(string(data), customer) || strings.Contains(string(data), known.Person) {
			t.Errorf("the export names the person: %s (%v)", data, err)
		}
		if held, err := profiles.Export(ctx, q, w.Org, w.App, subject, 1); err != nil || len(held) != 1 {
			t.Errorf("the limited export has %d (%v)", len(held), err)
		}
		return nil
	})

	elsewhere := w.NewID(t)
	for name, c := range map[string]struct{ tenant, organization, app string }{
		"another organisation": {elsewhere, elsewhere, w.App},
		"a borrowed name":      {elsewhere, w.Org, w.App},
		"another app":          {w.Org, w.Org, w.NewID(t)},
	} {
		w.queries(t, c.tenant, func(ctx context.Context, q *dbgen.Queries) error {
			numbers, err := profiles.Numbers(ctx, q, c.organization, c.app, subject.UserHashes)
			if err != nil || len(numbers) != 0 {
				t.Errorf("%s: numbers %x (%v)", name, numbers, err)
			}
			held, err := profiles.Export(ctx, q, c.organization, c.app, subject, 10)
			if err != nil || len(held) != 0 {
				t.Errorf("%s: export %+v (%v)", name, held, err)
			}
			if n, err := profiles.Erase(ctx, q, c.organization, c.app, subject); err != nil || n != 0 {
				t.Errorf("%s: erased %d (%v)", name, n, err)
			}
			return nil
		})
	}

	w.queries(t, w.Org, func(ctx context.Context, q *dbgen.Queries) error {
		if n, err := profiles.Erase(ctx, q, w.Org, w.App, subject); err != nil || n != 2 {
			t.Errorf("erased %d (%v), want 2", n, err)
		}
		return nil
	})
	known.User = ""
	w.wants(t, known, textrt.Profile{})
	w.wants(t, unknown, textrt.Profile{})
	w.wants(t, other, textrt.Profile{Locale: "en"})
}

// Verifies: SEC-162.
//
// The purge removes more than a batch holds, under the app's own retention
// time, in one organisation only.
func TestThePurgeRemovesAllThatIsDue_SEC_162(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	at := w.person("a", "production")
	w.save(t, at, textrt.Profile{Locale: "en"})
	err := w.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `INSERT INTO text_channel_profiles
			(organization_id, app_id, environment_id, channel, person_hash, locale, consent, updated_at)
			SELECT organization_id, app_id, environment_id, channel, lpad(to_hex(n), 64, '0'), locale, consent, updated_at
			  FROM text_channel_profiles, generate_series(1, 1000) n`)
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
	short, err := limits.Defaults().Tighten(limits.UserDataRetentionDays, limits.ScopeApp, 10)
	if err != nil {
		t.Fatal(err)
	}
	var asked []string
	set := func(_ context.Context, _ pgx.Tx, organization, app string) (limits.Set, error) {
		asked = append(asked, organization+"/"+app)
		return short, nil
	}
	later := w.now.AddDate(0, 0, 11)

	if n, err := profiles.Purge(t.Context(), w.DB, set, w.NewID(t), later); err != nil || n != 0 {
		t.Errorf("another organisation removed %d (%v)", n, err)
	}
	if n, err := profiles.Purge(t.Context(), w.DB, set, w.Org, w.now.AddDate(0, 0, 9)); err != nil || n != 0 {
		t.Errorf("removed %d before the time (%v)", n, err)
	}
	asked = nil
	if n, err := profiles.Purge(t.Context(), w.DB, set, w.Org, later); err != nil || n != 1001 {
		t.Errorf("removed %d (%v), want 1001", n, err)
	}
	if len(asked) == 0 || slices.ContainsFunc(asked, func(a string) bool { return a != w.Org+"/"+w.App }) {
		t.Errorf("the limits were read for %v", asked)
	}
	w.wants(t, at, textrt.Profile{})
}

// Verifies: SEC-162.
//
// One call takes no more than its batch, so that no transaction is long.
func TestAPurgeTakesItsBatch_SEC_162(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.save(t, w.person("a", "production"), textrt.Profile{Locale: "en"})
	var got []int64
	if err := w.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		if _, err := tx.Exec(ctx, `INSERT INTO text_channel_profiles
			(organization_id, app_id, environment_id, channel, person_hash, locale, consent, updated_at)
			SELECT organization_id, app_id, environment_id, channel, lpad(to_hex(n), 64, '0'), locale, consent, updated_at
			  FROM text_channel_profiles, generate_series(1, 24) n`); err != nil {
			return err
		}
		for range 4 {
			n, err := dbgen.New(tx).PurgeTextChannelProfiles(ctx, dbgen.PurgeTextChannelProfilesParams{
				OrganizationID: storage.MustUUID(w.Org), AppID: storage.MustUUID(w.App), Before: storage.Timestamp(w.now.AddDate(0, 0, 1)), Batch: 10,
			})
			if err != nil {
				return err
			}
			got = append(got, n)
		}
		return nil
	}); err != nil {
		t.Fatal(err)
	}
	if want := []int64{10, 10, 5, 0}; !slices.Equal(got, want) {
		t.Errorf("the calls removed %v, want %v", got, want)
	}
}

// Without the limits of an app nothing of it is removed.
func TestThePurgeStopsWithoutLimits(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	at := w.person("a", "production")
	w.save(t, at, textrt.Profile{Locale: "en"})
	broken := errors.New("no limits")
	set := func(context.Context, pgx.Tx, string, string) (limits.Set, error) { return limits.Set{}, broken }

	n, err := profiles.Purge(t.Context(), w.DB, set, w.Org, w.now.AddDate(10, 0, 0))

	if n != 0 || !errors.Is(err, broken) {
		t.Errorf("removed %d (%v)", n, err)
	}
	w.wants(t, at, textrt.Profile{Locale: "en"})
}
