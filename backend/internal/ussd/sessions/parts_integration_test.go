// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"context"
	"errors"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/analytics"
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
	"github.com/nightCode42/plux3/backend/internal/textmeter"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	storagedelegate "github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	userkeys "github.com/nightCode42/plux3/backend/internal/userdata/keyring"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/profiles"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions/parts"
	"github.com/nightCode42/plux3/backend/internal/ussd/telemetry"
)

// noSettings is never asked in these tests.
type noSettings struct{ runtimes.Settings }

// ring reads the keys of the apps with the rights of the api role, which
// serves them to a runtime.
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

// installed is a rig on a database, with the rights of the ussd role.
type installed struct {
	*rig
	*governancetest.World

	bank     *institution
	role     *storage.DB
	profiles *profiles.Store
	exporter *telemetry.Exporter
	meter    *textmeter.Meter
}

func install(t *testing.T) *installed {
	t.Helper()
	w := governancetest.New(t)
	ctx := t.Context()
	channel, err := runtimes.New(runtimes.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Settings: noSettings{}, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := channel.RotateChannelKey(ctx, w.Owner, w.App); err != nil {
		t.Fatal(err)
	}
	in := &installed{World: w, role: storagetest.AsRole(t, w.DB, "plux_ussd")}
	keys := ring{Keys: keyring.Keys{DB: w.DB, Crypter: w.Signer}, w: w}
	set := func(context.Context, string, string) (limits.Set, error) { return limits.Defaults(), nil }
	hosted, err := userdata.New(userdata.Options{DB: in.role, Keys: keys, Limits: set, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	if in.profiles, err = profiles.New(in.role, keys, w.Clock); err != nil {
		t.Fatal(err)
	}
	sms := func(db *storage.DB) *messaging.Service {
		s, err := messaging.New(messaging.Options{
			DB: db, Audit: w.Log, IDs: w.Gen, Counter: cache.NewMemory(w.Clock), Keys: keys, AnyRecipient: parts.AnyRecipient, Now: w.Clock,
			Limits: func(context.Context, pgx.Tx, messaging.Scope) (limits.Set, error) { return limits.Defaults(), nil },
		})
		if err != nil {
			t.Fatal(err)
		}
		return s
	}
	connect(t, w, sms(w.DB))
	if in.meter, err = textmeter.New(textmeter.NewPostgres(in.role, time.Now), w.Gen, time.Now); err != nil {
		t.Fatal(err)
	}
	if in.exporter, err = telemetry.New(telemetry.Options{
		Events: analytics.NewPostgres(in.role, nil), Dev: telemetry.NewPostgres(in.role, time.Now), Counter: in.meter, IDs: w.Gen, Now: time.Now,
	}); err != nil {
		t.Fatal(err)
	}
	bank, option := withInstitution(t)
	in.bank = bank
	in.rig = newRig(t, option, func(o *sessions.Options) {
		stores, err := parts.Stores(hosted, bank.people.Storage, set)
		if err != nil {
			t.Fatal(err)
		}
		pushes, err := push.New(push.Options{
			DB: in.role, Audit: w.Log, IDs: w.Gen, Keys: keys, Now: w.Clock,
			Limits: func(context.Context, pgx.Tx, push.Scope) (limits.Set, error) { return limits.Defaults(), nil },
		})
		if err != nil {
			t.Fatal(err)
		}
		o.Parts.Acted, o.Parts.Telemetry = pushes.Acted, in.exporter
		o.Parts.Profiles, o.Parts.Stores, o.Parts.Messages = in.profiles, stores, parts.NewMessages(sms(in.role))
	})
	in.routes.targets["847"] = routing.Target{Kind: routing.KindApp, App: routing.AppRef{Organization: w.Org, App: w.App, Environment: w.Envs["production"]}}
	return in
}

// connect lets production send through a simulated operator.
func connect(t *testing.T, w *governancetest.World, sms *messaging.Service) {
	t.Helper()
	svc, err := connections.New(connections.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, AllowSimulator: true, Now: w.Clock, Limits: w.Limits})
	if err != nil {
		t.Fatal(err)
	}
	c, err := svc.Create(t.Context(), w.Owner, "simulator", connections.Settings{Name: "Operator"})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := sms.UpdateSettings(t.Context(), w.Owner, messaging.Settings{App: w.App, Environment: w.Envs["production"], Adapter: c.Adapter.ID, Sender: "Demo"}); err != nil {
		t.Fatal(err)
	}
}

// rows returns every row of the tables, as text.
func (in *installed) rows(tables ...string) string {
	in.t.Helper()
	var all strings.Builder
	for _, table := range tables {
		var text string
		if err := in.Tx(in.t.Context(), func(ctx context.Context, tx pgx.Tx) error {
			return tx.QueryRow(ctx, `SELECT coalesce(string_agg(x::text, E'\n'), '') FROM `+table+` x`).Scan(&text) // a table named by a test
		}); err != nil {
			in.t.Fatal(err)
		}
		if text == "" {
			in.t.Errorf("%s has no row", table)
		}
		all.WriteString(text)
	}
	return all.String()
}

// Verifies: CHN-015, CHN-016, CHN-022, CHN-027, CHN-030, USSD-018, USSD-038.
//
// A session keeps the choices and the data of its caller in the database and
// queues an SMS to them, with the rights of the ussd role. No row shows the
// number, the customer or a value.
func TestASessionOnTheDatabase_CHN_016(t *testing.T) {
	t.Parallel()
	in := install(t)
	in.releases.all[1] = fixture{sequence: 1, channel: `"consent": true, `}.release(t)
	in.dial("*847#").sees("May we record").choose("No")
	in.choose("Vault").choose("Keep").sees("kept")
	in.choose("Text me").sees("sent", "!not sent")
	in.dial("*847#").sees("!May we record", "My money")
	if err := errors.Join(in.exporter.Flush(t.Context()), in.meter.Flush(t.Context())); err != nil {
		t.Fatal(err)
	}
	rows := in.rows("analytics_text_events", "ussd_usage", "text_channel_profiles", "user_data", "sms_messages", "ussd_push_actions", "audit_log")
	for _, x := range []string{strings.TrimPrefix(number, "+"), "cust-8841", "kept", "Receipt r-1"} {
		if strings.Contains(rows, x) {
			t.Error("a row shows a personal value")
		}
	}
	in.silent(number, "cust-8841", "kept", "Receipt r-1")
}

// Verifies: CHN-017, CHN-018.
//
// Where the institution keeps the data, it is asked for it, and Plux has
// none. Somebody it does not know has no data with Plux.
func TestTheInstitutionKeepsTheData_CHN_017(t *testing.T) {
	t.Parallel()
	in := install(t)
	in.releases.all[1] = fixture{sequence: 1, userData: textrt.UserDataInstitution}.release(t)
	in.dial("*847#").choose("Vault").choose("Keep").sees("not kept")
	server, err := storagedelegate.New(storagedelegate.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	in.bank.storage = server
	in.dial("*847#").choose("Vault").choose("Keep").sees("kept", "!not kept")
	var n int
	if err := in.Tx(t.Context(), func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT count(*) FROM user_data`).Scan(&n)
	}); err != nil || n != 0 {
		t.Errorf("Plux has %d records of the institution (%v)", n, err)
	}
	in.releases.all[1] = fixture{sequence: 1}.release(t)
	in.bank.none = true
	in.dial("*847#").choose("Vault").choose("Keep").sees("not kept")
}

// Verifies: USSD-023, USSD-026.
//
// The audit log takes every event of a session, with the rights of the ussd
// role, and nothing else.
func TestTheAuditLogTakesEveryEvent_USSD_023(t *testing.T) {
	t.Parallel()
	in := install(t)
	a := parts.NewAuditor(in.role, in.Log)
	r := session.Record{Organization: in.Org, App: in.App, Environment: "production", Session: "s-1", NumberHash: strings.Repeat("a", 64)}
	for _, e := range session.Events() {
		r.Event = e
		if err := a.Record(t.Context(), r); err != nil {
			t.Errorf("%s: %v", e, err)
		}
		if got := in.Audit(t, audit.Action(e)); len(got) != 1 || got[0].TargetID != "s-1" || !strings.Contains(got[0].Detail, r.NumberHash) {
			t.Errorf("%s is in the log as %+v", e, got)
		}
	}
	r.Event = "ussd.made_up"
	if err := a.Record(t.Context(), r); err == nil {
		t.Error("the log took an event it does not know")
	}
}
