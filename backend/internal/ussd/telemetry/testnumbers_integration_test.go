// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package telemetry_test

import (
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"
	"google.golang.org/protobuf/proto"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textkeys"
	"github.com/nightCode42/plux3/backend/internal/ussd/telemetry"
)

const (
	mine   = "+251911234567"
	theirs = "+251922345678"
)

type allow struct {
	*governancetest.World
	numbers *telemetry.Numbers
	store   *telemetry.Postgres
	limits  limits.Set
}

func newAllow(t *testing.T) *allow {
	t.Helper()
	w := &allow{World: governancetest.New(t), limits: limits.Defaults()}
	w.numbers = &telemetry.Numbers{
		DB: w.DB, IDs: w.Gen, Now: w.Clock,
		Hash: func(_ context.Context, _ *dbgen.Queries, _, number string) (string, error) {
			return "hash" + number[len(number)-4:], nil
		},
		Limits: func(context.Context, pgx.Tx, string) (limits.Set, error) { return w.limits, nil },
	}
	w.store = telemetry.NewPostgres(w.DB, w.Clock)
	return w
}

func (w *allow) add(t *testing.T, environment, number, label string, ttl time.Duration) telemetry.TestNumber {
	t.Helper()
	out, err := w.numbers.Allow(t.Context(), w.Owner, w.App, environment, number, label, ttl)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

func (w *allow) list(t *testing.T, environment string) []telemetry.TestNumber {
	t.Helper()
	out, err := w.numbers.List(t.Context(), w.Owner, w.App, environment)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

func (w *allow) follows(t *testing.T, store *telemetry.Postgres, environment, hash string, want bool) {
	t.Helper()
	got, err := store.IsTestNumber(t.Context(), w.Org, w.App, w.Envs[environment], hash)
	if err != nil || got != want {
		t.Errorf("%s in %s is a test number: %t (%v), want %t", hash, environment, got, err, want)
	}
}

func wantCode(t *testing.T, name string, err error, want plxerr.Code) {
	t.Helper()
	if code, _ := plxerr.CodeOf(err); code != want {
		t.Errorf("%s: %v, want %v", name, err, want)
	}
	if err != nil && strings.Contains(err.Error(), "911234567") {
		t.Errorf("%s: the refusal names the number", name)
	}
}

// Verifies: USSD-038.
//
// A number is allowlisted for at most a day in one environment, listed without
// the number, and removed.
func TestANumberIsAllowlistedForAtMostADay_USSD_038(t *testing.T) {
	t.Parallel()
	w := newAllow(t)

	whole := w.add(t, "production", mine, "mine", 0)
	short := w.add(t, "production", theirs, "theirs", time.Minute)

	if !whole.ExpiresAt.Equal(w.Now.Add(telemetry.MaxTestNumberTTL)) || !short.ExpiresAt.Equal(w.Now.Add(time.Minute)) {
		t.Errorf("they end at %s and %s", whole.ExpiresAt, short.ExpiresAt)
	}
	got := w.list(t, "production")
	if len(got) != 2 || got[0] != short || got[1] != whole {
		t.Errorf("listed %+v", got)
	}
	if other := w.list(t, "staging"); len(other) != 0 {
		t.Errorf("staging lists %+v", other)
	}
	w.follows(t, w.store, "production", "hash4567", true)
	w.follows(t, w.store, "staging", "hash4567", false)

	w.Now = w.Now.Add(time.Minute)
	if got := w.list(t, "production"); len(got) != 1 || got[0].Label != "mine" {
		t.Errorf("after a minute %+v", got)
	}
	wantCode(t, "another environment", w.numbers.Remove(t.Context(), w.Owner, w.App, "staging", whole.ID), plxerr.ResourceNotFound)
	wantCode(t, "not an id", w.numbers.Remove(t.Context(), w.Owner, w.App, "production", "mine"), plxerr.ResourceNotFound)
	if err := w.numbers.Remove(t.Context(), w.Owner, w.App, "production", whole.ID); err != nil {
		t.Fatal(err)
	}
	wantCode(t, "removed twice", w.numbers.Remove(t.Context(), w.Owner, w.App, "production", whole.ID), plxerr.ResourceNotFound)
	if got := w.list(t, "production"); len(got) != 0 {
		t.Errorf("still listed %+v", got)
	}
}

// Verifies: USSD-038.
func TestAllowIsRefused_USSD_038(t *testing.T) {
	t.Parallel()
	w := newAllow(t)
	nobody := w.Owner
	nobody.Permissions, nobody.AppPermissions, nobody.EnvPermissions = nil, nil, nil
	noStepUp := w.Owner
	noStepUp.Identity = auth.Identity{Kind: auth.KindUser, ID: w.Owner.ID, UserID: w.Owner.UserID, SecondFactor: true}
	stale := w.Owner
	stale.Identity = w.Owner.WithStepUp(time.Hour)
	elsewhere := w.Owner
	elsewhere.OrganizationID = w.NewID(t)

	for name, c := range map[string]struct {
		who                      auth.Principal
		app, environment, number string
		ttl                      time.Duration
		want                     plxerr.Code
	}{
		"no permission":        {nobody, w.App, "production", mine, 0, plxerr.PermissionDenied},
		"no step-up":           {noStepUp, w.App, "production", mine, 0, plxerr.StepUpRequired},
		"a stale step-up":      {stale, w.App, "production", mine, 0, plxerr.StepUpExpired},
		"another organisation": {elsewhere, w.App, "production", mine, 0, plxerr.ResourceNotFound},
		"app is not an id":     {w.Owner, "demo", "production", mine, 0, plxerr.ResourceNotFound},
		"no such app":          {w.Owner, w.NewID(t), "production", mine, 0, plxerr.ResourceNotFound},
		"no such environment":  {w.Owner, w.App, "moon", mine, 0, plxerr.ResourceNotFound},
		"a national number":    {w.Owner, w.App, "production", "0911234567", 0, plxerr.InvalidFormat},
		"too short":            {w.Owner, w.App, "production", "+251911", 0, plxerr.InvalidFormat},
		"more than a day":      {w.Owner, w.App, "production", mine, 24*time.Hour + time.Second, plxerr.InvalidFormat},
		"a negative time":      {w.Owner, w.App, "production", mine, -time.Second, plxerr.InvalidFormat},
	} {
		_, err := w.numbers.Allow(t.Context(), c.who, c.app, c.environment, c.number, "x", c.ttl)
		wantCode(t, name, err, c.want)
	}
	if got := w.list(t, "production"); len(got) != 0 {
		t.Errorf("a refused number is listed: %+v", got)
	}
}

// Verifies: USSD-038, LIM-001.
//
// An app has at most ussd.testNumbersPerApp numbers over its environments;
// renewing one of them and an expired one do not count.
func TestTheNumberOfTestNumbersIsLimited_USSD_038(t *testing.T) {
	t.Parallel()
	w := newAllow(t)
	one, err := limits.Defaults().Tighten(limits.UssdTestNumbersPerApp, limits.ScopeApp, 1)
	if err != nil {
		t.Fatal(err)
	}
	w.limits = one
	first := w.add(t, "production", mine, "a", time.Minute)

	_, err = w.numbers.Allow(t.Context(), w.Owner, w.App, "staging", theirs, "b", 0)
	wantCode(t, "a second number", err, plxerr.LimitExceeded)
	again := w.add(t, "production", mine, "renamed", time.Hour)
	if got := w.list(t, "production"); len(got) != 1 || got[0].ID != first.ID || again.ID != first.ID || got[0].Label != "renamed" {
		t.Errorf("renewing made %+v", got)
	}

	w.Now = w.Now.Add(time.Hour)
	w.add(t, "staging", theirs, "b", 0)
}

// A failure to hash, to read limits or to make an identifier allows nothing.
func TestAllowFailsClosed(t *testing.T) {
	t.Parallel()
	w := newAllow(t)
	broken := errors.New("down")
	for name, breaks := range map[string]func(*telemetry.Numbers){
		"hash": func(n *telemetry.Numbers) {
			n.Hash = func(context.Context, *dbgen.Queries, string, string) (string, error) { return "", broken }
		},
		"limits": func(n *telemetry.Numbers) {
			n.Limits = func(context.Context, pgx.Tx, string) (limits.Set, error) { return limits.Set{}, broken }
		},
		"identifiers": func(n *telemetry.Numbers) { n.IDs = failingIDs{broken} },
	} {
		n := *w.numbers
		breaks(&n)
		if _, err := n.Allow(t.Context(), w.Owner, w.App, "production", mine, "x", 0); !errors.Is(err, broken) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if got := w.list(t, "production"); len(got) != 0 {
		t.Errorf("listed %+v", got)
	}
}

type failingIDs struct{ err error }

func (f failingIDs) New() (string, error) { return "", f.err }

// Verifies: USSD-038, SEC-092.
//
// The api role hashes a number with the app's first key, as the server
// runtimes do, and cannot before the app has one.
func TestTheHashIsThatOfTheRuntimes_USSD_038(t *testing.T) {
	t.Parallel()
	w := newAllow(t)
	configs, err := seccfg.New(seccfg.Options{DB: w.DB, Audit: w.Log, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	svc, err := runtimes.New(runtimes.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Limits: limits.Defaults(), Crypter: w.Signer, Settings: configs, Now: w.Clock,
	})
	if err != nil {
		t.Fatal(err)
	}
	w.numbers.Hash = telemetry.NumberHasher(w.Signer)

	_, err = w.numbers.Allow(t.Context(), w.Owner, w.App, "production", mine, "x", 0)
	wantCode(t, "an app without a key", err, plxerr.ResourceNotFound)
	for range 2 {
		if _, err := svc.RotateChannelKey(t.Context(), w.Owner, w.App); err != nil {
			t.Fatal(err)
		}
		w.Now = w.Now.Add(time.Second)
	}
	w.Owner.Identity = w.Owner.WithStepUp(0)
	w.add(t, "production", mine, "x", 0)

	var want, stored string
	err = w.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		err := runtimes.OpenChannelKeys(ctx, dbgen.New(tx), w.Signer, w.App, func(_ string, key []byte) error {
			if want != "" {
				return nil
			}
			secret, err := textkeys.Derive(key, textkeys.NumberHash)
			if err != nil {
				return err
			}
			m := hmac.New(sha256.New, secret)
			_, _ = m.Write([]byte(mine))
			want = hex.EncodeToString(m.Sum(nil))
			return nil
		})
		if err != nil {
			return err
		}
		return tx.QueryRow(ctx, "SELECT number_hash FROM ussd_test_numbers").Scan(&stored)
	})
	if err != nil {
		t.Fatal(err)
	}
	if stored != want || want == "" {
		t.Errorf("stored %q, want %q", stored, want)
	}
	w.follows(t, w.store, "production", want, true)

	err = w.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		_, err := telemetry.NumberHasher(w.Signer)(ctx, dbgen.New(tx), "demo", mine)
		return err
	})
	if err == nil || strings.Contains(err.Error(), "911234567") {
		t.Errorf("an app named by its key: %v", err)
	}
}

// Verifies: USSD-038.
//
// The list of an app is asked for again after five seconds, and a number stops
// at its expiry even within them.
func TestTheAllowlistIsCachedBriefly_USSD_038(t *testing.T) {
	t.Parallel()
	w := newAllow(t)
	w.follows(t, w.store, "production", "hash4567", false)
	added := w.add(t, "production", mine, "x", time.Minute)

	w.Now = w.Now.Add(4 * time.Second)
	w.follows(t, w.store, "production", "hash4567", false)
	w.Now = w.Now.Add(time.Second)
	w.follows(t, w.store, "production", "hash4567", true)

	w.Now = added.ExpiresAt.Add(-time.Second)
	w.follows(t, w.store, "production", "hash4567", true)
	w.Now = added.ExpiresAt
	w.follows(t, w.store, "production", "hash4567", false)

	w.add(t, "production", mine, "x", time.Minute)
	fresh := telemetry.NewPostgres(w.DB, w.Clock)
	if got, err := fresh.IsTestNumber(t.Context(), w.NewID(t), w.App, w.Envs["production"], "hash4567"); err != nil || got {
		t.Errorf("another organisation follows the number: %t (%v)", got, err)
	}
}

func event(t *testing.T, message string) []byte {
	t.Helper()
	data, err := proto.Marshal(&pluxv1.DevEvent{Payload: &pluxv1.DevEvent_Log{Log: &pluxv1.LogEvent{Message: message}}})
	if err != nil {
		t.Fatal(err)
	}
	return data
}

// Verifies: USSD-038.
//
// Dev events are read in order after a sequence, by the environment's own
// organisation, and go after an hour.
func TestDevEventsAreReadAndForgotten_USSD_038(t *testing.T) {
	t.Parallel()
	w := newAllow(t)
	write := func(environment string, messages ...string) {
		t.Helper()
		var list []telemetry.DebugEvent
		for _, m := range messages {
			list = append(list, telemetry.DebugEvent{Time: w.Now, Event: event(t, m)})
		}
		if err := w.store.WriteDebug(t.Context(), w.Org, w.App, w.Envs[environment], list); err != nil {
			t.Fatal(err)
		}
	}
	read := func(after uint64, limit int) (out []string, last uint64) {
		t.Helper()
		events, err := w.numbers.Read(t.Context(), w.Owner, w.App, "production", after, limit)
		if err != nil {
			t.Fatal(err)
		}
		for _, e := range events {
			out, last = append(out, e.GetLog().Message), e.Sequence
		}
		return out, last
	}
	write("production", "one", "two")
	write("staging", "other")
	write("production", "three")

	got, last := read(0, 2)
	rest, _ := read(last, 10)
	if !slices.Equal(got, []string{"one", "two"}) || !slices.Equal(rest, []string{"three"}) {
		t.Errorf("read %v then %v", got, rest)
	}
	elsewhere := w.Owner
	elsewhere.OrganizationID = w.NewID(t)
	_, err := w.numbers.Read(t.Context(), elsewhere, w.App, "production", 0, 10)
	wantCode(t, "another organisation", err, plxerr.ResourceNotFound)

	w.Now = w.Now.Add(time.Hour + time.Second)
	write("production", "late")
	if got, _ := read(0, 10); !slices.Equal(got, []string{"late"}) {
		t.Errorf("after an hour %v", got)
	}

	err = w.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, "UPDATE ussd_debug_events SET event = '\\xff'")
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
	if events, err := w.numbers.Read(t.Context(), w.Owner, w.App, "production", 0, 10); err == nil || len(events) != 0 {
		t.Errorf("a broken event was read: %v (%v)", events, err)
	}
}

func TestIdentifiersOfASessionAreChecked(t *testing.T) {
	t.Parallel()
	w := newAllow(t)
	env := w.Envs["production"]
	for name, c := range map[string][3]string{
		"organisation": {"acme", w.App, env},
		"app":          {w.Org, "demo", env},
		"environment":  {w.Org, w.App, "production"},
	} {
		_, err := w.store.IsTestNumber(t.Context(), c[0], c[1], c[2], "hash")
		wantCode(t, name, err, plxerr.InvalidFormat)
		wantCode(t, name, w.store.WriteDebug(t.Context(), c[0], c[1], c[2], nil), plxerr.InvalidFormat)
	}
	other := w.NewID(t)
	list := []telemetry.DebugEvent{{Time: w.Now, Event: event(t, "x")}}
	if err := w.store.WriteDebug(t.Context(), w.Org, other, env, list); err == nil {
		t.Error("an event of an app that does not exist was stored")
	}
}
