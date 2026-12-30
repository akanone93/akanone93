// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package parts_test

import (
	"context"
	"encoding/json"
	"strings"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/messaging/keyring"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	userkeys "github.com/nightCode42/plux3/backend/internal/userdata/keyring"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions/parts"
)

var noScope messaging.Scope

type noSettings struct{ runtimes.Settings }

// ring reads the keys of the apps with the rights of the api role.
type ring struct {
	keyring.Keys

	w *governancetest.World
}

func (r ring) dataKey(ctx context.Context, app, id string) (key []byte, found string, err error) {
	err = r.w.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error {
		all, err := userkeys.Keys(ctx, dbgen.New(tx), r.w.Signer, app)
		for _, k := range all {
			if key == nil && (id == "" || id == k.ID) {
				key, found = k.Secret, k.ID
			}
		}
		return err
	})
	return key, found, err
}

func (r ring) UserDataKey(ctx context.Context, _, app string) (key []byte, id string, err error) {
	return r.dataKey(ctx, app, "")
}

func (r ring) OpenUserDataKey(ctx context.Context, _, app, id string) ([]byte, error) {
	key, _, err := r.dataKey(ctx, app, id)
	return key, err
}

func installed(t *testing.T) (*governancetest.World, *storage.DB, ring) {
	t.Helper()
	w := governancetest.New(t)
	channel, err := runtimes.New(runtimes.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Settings: noSettings{}, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := channel.RotateChannelKey(t.Context(), w.Owner, w.App); err != nil {
		t.Fatal(err)
	}
	return w, storagetest.AsRole(t, w.DB, "plux_ussd"), ring{Keys: keyring.Keys{DB: w.DB, Crypter: w.Signer}, w: w}
}

func count(t *testing.T, w *governancetest.World, query string) (n int, text string) {
	t.Helper()
	if err := w.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT count(*), coalesce(string_agg(x::text, E'\n'), '') FROM `+query+` x`).Scan(&n, &text) // a table named by a test
	}); err != nil {
		t.Fatal(err)
	}
	return n, text
}

// Verifies: CHN-027, CHN-008.
//
// The SMS of a session are queued for the caller with the rights of the ussd
// role. A plugin that declares no messaging in the release of the session
// sends none, and no row shows the number.
func TestSessionMessages_CHN_027(t *testing.T) {
	t.Parallel()
	w, role, keys := installed(t)
	service := func(db *storage.DB) *messaging.Service {
		s, err := messaging.New(messaging.Options{
			DB: db, Audit: w.Log, IDs: w.Gen, Counter: cache.NewMemory(w.Clock), Keys: keys, AnyRecipient: parts.AnyRecipient, Now: w.Clock,
			Limits: func(context.Context, pgx.Tx, messaging.Scope) (limits.Set, error) { return limits.Defaults(), nil },
		})
		if err != nil {
			t.Fatal(err)
		}
		return s
	}
	conns, err := connections.New(connections.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, AllowSimulator: true, Now: w.Clock, Limits: w.Limits})
	if err != nil {
		t.Fatal(err)
	}
	c, err := conns.Create(t.Context(), w.Owner, "simulator", connections.Settings{Name: "Operator"})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := service(w.DB).UpdateSettings(t.Context(), w.Owner, messaging.Settings{App: w.App, Environment: w.Envs["production"], Adapter: c.Adapter.ID, Sender: "Demo"}); err != nil {
		t.Fatal(err)
	}
	m := parts.NewMessages(service(role))
	step := sessions.Step{Number: number, Serving: &release.Serving{Release: releaseOf(t, "plux")}}
	step.Organization, step.App, step.Environment = w.Org, w.App, w.Envs["production"]

	if err := m.SendText(t.Context(), step, "your result", "key-1"); err != nil {
		t.Fatal(err)
	}
	if err := m.SendTemplate(t.Context(), step, textrt.TemplateSMS{Plugin: "vault", Template: "receipt", Text: "Receipt", IdempotencyKey: "key-2"}); err != nil {
		t.Fatal(err)
	}
	if err := m.SendTemplate(t.Context(), step, textrt.TemplateSMS{Plugin: "other", Template: "receipt", Text: "Receipt", IdempotencyKey: "key-3"}); err == nil {
		t.Error("a plugin without the capability sent an SMS")
	}
	without := step
	without.Serving = nil
	if err := m.SendTemplate(t.Context(), without, textrt.TemplateSMS{Plugin: "vault", Template: "receipt", Text: "Receipt", IdempotencyKey: "key-4"}); err == nil {
		t.Error("a step without its release sent a template")
	}
	n, rows := count(t, w, "sms_messages")
	if n != 2 || strings.Contains(rows, strings.TrimPrefix(number, "+")) {
		t.Errorf("%d rows, or a row shows the number", n)
	}
}

// Verifies: CHN-015, CHN-016.
//
// With Plux the data of a person is kept for them alone.
func TestTheHostedStore_CHN_016(t *testing.T) {
	t.Parallel()
	w, role, keys := installed(t)
	set := parts.Limits(limits.Defaults())
	hosted, err := userdata.New(userdata.Options{DB: role, Keys: keys, Limits: set, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	stores, err := parts.Stores(hosted, func(context.Context, sessions.Step) (userdata.Delegate, error) {
		t.Error("the institution was asked")
		return userdata.Delegate{}, nil
	}, set)
	if err != nil {
		t.Fatal(err)
	}
	rel := releaseOf(t, "plux")
	storeOf := func(user string) textrt.Store {
		t.Helper()
		step := sessions.Step{User: user, Number: number, Serving: &release.Serving{Release: rel}}
		step.Organization, step.App, step.Environment = w.Org, w.App, w.Envs["production"]
		s, err := stores(t.Context(), step)
		if err != nil {
			t.Fatal(err)
		}
		return s
	}
	if _, err := storeOf("cust-1").Put(t.Context(), "notes", textrt.Record{Key: "a", Value: json.RawMessage(`"kept"`)}); err != nil {
		t.Fatal(err)
	}
	if got, err := storeOf("cust-1").Get(t.Context(), "notes", "a"); err != nil || string(got.Value) != `"kept"` {
		t.Errorf("the record is %s, %v", got.Value, err)
	}
	if got, err := storeOf("cust-2").Get(t.Context(), "notes", "a"); err != nil || got.Version != 0 {
		t.Errorf("another person reads the record: %v", err)
	}
	if _, rows := count(t, w, "user_data"); strings.Contains(rows, "kept") || strings.Contains(rows, "cust-1") {
		t.Error("a row shows a personal value")
	}
}

// Verifies: USSD-023, USSD-026.
//
// What a person proved is appended to the log of their organisation, which
// names them by the hash of their number. An event the log does not know is
// refused and writes nothing.
func TestAuditor_USSD_023(t *testing.T) {
	t.Parallel()
	w, role, _ := installed(t)
	a := parts.NewAuditor(role, w.Log)
	r := session.Record{Organization: w.Org, App: w.App, Environment: "production", Session: "s-1", NumberHash: strings.Repeat("a", 64), Event: session.Events()[0]}
	if err := a.Record(t.Context(), r); err != nil {
		t.Fatal(err)
	}
	got := w.Audit(t, audit.Action(r.Event))
	if len(got) != 1 || got[0].TargetID != "s-1" || !strings.Contains(got[0].Detail, r.NumberHash) {
		t.Errorf("the log has %+v", got)
	}
	before, _ := count(t, w, "audit_log")
	unknown := r
	unknown.Event = "ussd.made_up"
	if err := a.Record(t.Context(), unknown); err == nil {
		t.Error("the log took an event it does not know")
	}
	other := r
	other.Organization = "not-an-organisation"
	if err := a.Record(t.Context(), other); err == nil {
		t.Error("the log took an entry for an organisation that is none")
	}
	if after, _ := count(t, w, "audit_log"); after != before {
		t.Errorf("%d entries were written by refused records", after-before)
	}
}
