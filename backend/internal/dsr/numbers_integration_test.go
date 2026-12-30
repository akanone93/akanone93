// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package dsr_test

import (
	"context"
	"strings"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/dsr"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// seedMessage records one SMS from a tenant's app to a number. One that waits
// has its sealed text.
func (w *world) seedMessage(x tenant, number, state string) {
	w.t.Helper()
	var hash, sealed []byte
	if err := w.db.InTx(context.Background(), storage.Tenant{OrganizationID: x.org}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		hash, err = w.options.NumberHash(ctx, dbgen.New(tx), x.org, x.app, number)
		return err //nolint:wrapcheck // a test
	}); err != nil || hash == nil {
		w.t.Fatalf("the hash of a number: %d bytes, %v", len(hash), err)
	}
	if state == "queued" {
		sealed = []byte("sealed text")
	}
	w.exec(x.org, `INSERT INTO sms_messages (id, organization_id, app_id, environment_id, plugin, template, channel, adapter_id, state, segments, number_hash, sealed,
			key_id, next_attempt_at, expires_at, idempotency_key, created_at, updated_at)
		VALUES ($1::uuid, $2, $3, $4, 'wallet', 'receipt', 'sms', $1::uuid, $5, 1, $6, $7, $1::uuid, now(), now(), $1::text, now(), now())`,
		w.id(), x.org, x.app, x.env, state, hash, sealed)
}

// seedSessions records what the sessions of a number leave behind in a
// tenant's app: a push, the time of an action, an event and a test number.
func (w *world) seedSessions(x tenant, number string) {
	w.t.Helper()
	var hash []byte
	if err := w.db.InTx(context.Background(), storage.Tenant{OrganizationID: x.org}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		hash, err = w.options.NumberHash(ctx, dbgen.New(tx), x.org, x.app, number)
		return err //nolint:wrapcheck // a test
	}); err != nil || hash == nil {
		w.t.Fatalf("the hash of a number: %d bytes, %v", len(hash), err)
	}
	w.exec(x.org, `INSERT INTO ussd_pushes (id, organization_id, app_id, environment_id, push_use, plugin, page, adapter_id, short_code, number_hash, sealed,
			key_id, next_attempt_at, expires_at, idempotency_key, created_at, updated_at)
		VALUES ($1::uuid, $2, $3, $4, 'confirmation', 'wallet', 'confirm', $1::uuid, '*804#', $5, 'sealed text', $1::uuid, now(), now(), $1::text, now(), now())`,
		w.id(), x.org, x.app, x.env, hash)
	w.exec(x.org, `INSERT INTO ussd_push_actions (organization_id, app_id, environment_id, number_hash, acted_at) VALUES ($1, $2, $3, $4, now())`,
		x.org, x.app, x.env, hash)
	w.exec(x.org, `INSERT INTO analytics_text_events (id, organization_id, app_id, environment_id, channel, user_hash, name, time)
		VALUES ($1, $2, $3, $4, 'ussd', encode($5::bytea, 'hex'), 'screen_view', now())`, w.id(), x.org, x.app, x.env, hash)
	w.exec(x.org, `INSERT INTO ussd_test_numbers (id, organization_id, app_id, environment_id, number_hash, label, expires_at, created_by)
		VALUES ($1, $2, $3, $4, encode($5::bytea, 'hex'), 'my phone', now(), 'somebody')`, w.id(), x.org, x.app, x.env, hash)
}

// seedProfile records the choice of the person with a number, whom the
// institution knows as user, or not.
func (w *world) seedProfile(x tenant, number, user, locale string) {
	w.t.Helper()
	var hash, known []byte
	if err := w.db.InTx(context.Background(), storage.Tenant{OrganizationID: x.org}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		var err error
		if hash, err = w.options.NumberHash(ctx, q, x.org, x.app, number); err != nil || user == "" {
			return err //nolint:wrapcheck // a test
		}
		all, err := w.options.UserData.Hashes(ctx, q, x.org, x.app, user)
		if err == nil {
			known = all[0]
		}
		return err //nolint:wrapcheck // a test
	}); err != nil {
		w.t.Fatal(err)
	}
	w.exec(x.org, `INSERT INTO text_channel_profiles (organization_id, app_id, environment_id, channel, person_hash, user_hash, locale, consent, updated_at)
		VALUES ($1, $2, $3, 'ussd', encode($4::bytea, 'hex'), $5, $6, 'granted', now())`, x.org, x.app, x.env, hash, known, locale)
}

// What the sessions of a person leave behind is exported and erased with the
// number, and nobody else's. The hash in a store that keeps it as text is the
// same as in the others.
//
// Verifies: SEC-162, USSD-029, USSD-038, CHN-022.
func TestSessions_ExportAndErase_SEC_162(t *testing.T) {
	w := newWorld(t)
	ctx := context.Background()
	const number, neighbour = "+251911000001", "+251911000002"
	person := dsr.Subject{Kind: dsr.KindEndUser, ID: number, AppID: w.a.app}
	w.seedEndUser(w.a, "customer-1", 1, w.a.env)
	w.seedSessions(w.a, number)
	w.seedSessions(w.a, neighbour)

	archive, err := w.svc.Export(ctx, w.a.admin, person)
	if err != nil {
		t.Fatal(err)
	}
	text := string(archive.JSON)
	for _, want := range []string{"ussd_pushes", "ussd_push_actions", "analytics_text_events", "ussd_test_numbers", "*804#", "screen_view", "my phone"} {
		if !strings.Contains(text, want) {
			t.Errorf("the archive lacks %q", want)
		}
	}
	if archive.Rows != 4 {
		t.Errorf("the archive has %d rows, want one of each store", archive.Rows)
	}
	if strings.Contains(text, "sealed") || strings.Contains(strings.ToLower(text), "hash") {
		t.Error("the archive has the sealed part or the hash of the number")
	}

	erased, err := w.svc.Erase(ctx, w.a.admin, person)
	if err != nil || len(erased.Erased) != 4 {
		t.Fatalf("the erasure is %+v, %v; want four stores", erased.Erased, err)
	}
	for _, table := range []string{"ussd_pushes", "ussd_push_actions", "analytics_text_events", "ussd_test_numbers"} {
		if n := w.number(w.a, `SELECT count(*) FROM `+table); n != 1 {
			t.Errorf("%s has %d rows, want that of the neighbour", table, n)
		}
	}
}

// What a person chose on a text channel is found by their number, and by the
// institution's identity of them once a session had it. A neighbour's stays.
//
// Verifies: SEC-162, USSD-018, CHN-021.
func TestProfiles_ExportAndErase_SEC_162(t *testing.T) {
	w := newWorld(t)
	ctx := context.Background()
	const number, neighbour, customer = "+251911000001", "+251911000002", "customer-1"
	w.seedEndUser(w.a, customer, 1, w.a.env)
	for _, id := range []string{number, customer} {
		w.seedProfile(w.a, number, customer, "am")
		w.seedProfile(w.a, neighbour, "", "om")
		person := dsr.Subject{Kind: dsr.KindEndUser, ID: id, AppID: w.a.app}
		archive, err := w.svc.Export(ctx, w.a.admin, person)
		if err != nil {
			t.Fatal(err)
		}
		if text := string(archive.JSON); !strings.Contains(text, `"locale":"am"`) || strings.Contains(text, `"om"`) || strings.Contains(strings.ToLower(text), "hash") {
			t.Errorf("the archive for %s does not have the choice of the person, and only that", id)
		}
		if _, err := w.svc.Erase(ctx, w.a.admin, person); err != nil {
			t.Fatal(err)
		}
		if n := w.number(w.a, `SELECT count(*) FROM text_channel_profiles WHERE locale = 'om'`); n != 1 {
			t.Errorf("%d rows of the neighbour are left", n)
		}
		if n := w.number(w.a, `SELECT count(*) FROM text_channel_profiles`); n != 1 {
			t.Errorf("%d rows are left, want that of the neighbour", n)
		}
		w.exec(w.a.org, `DELETE FROM text_channel_profiles`)
	}
}

// numberTables are the stores keyed by a number.
var numberTables = []string{"sms_messages", "ussd_pushes", "ussd_push_actions", "analytics_text_events", "ussd_test_numbers"}

// A request that names the institution's identity of a person reaches what is
// kept under every number a session has seen them with, also when an earlier
// erasure stopped half way. Whoever is not linked to the identity keeps
// everything.
//
// Verifies: SEC-162, USSD-029, USSD-038, CHN-021.
func TestIdentityReachesNumbers_SEC_162(t *testing.T) {
	w := newWorld(t)
	ctx := context.Background()
	const number, second, neighbour, customer = "+251911000001", "+251911000002", "+251911000003", "customer-1"
	w.seedEndUser(w.a, customer, 1, w.a.env)
	for _, n := range []string{number, second, neighbour} {
		w.seedMessage(w.a, n, "sent")
		w.seedSessions(w.a, n)
	}
	w.seedProfile(w.a, number, customer, "am")
	w.seedProfile(w.a, second, customer, "am")
	w.seedProfile(w.a, neighbour, "customer-2", "om")
	person := dsr.Subject{Kind: dsr.KindEndUser, ID: customer, AppID: w.a.app}

	sections := w.exportSections(w.a.admin, person)
	for _, table := range append([]string{"text_channel_profiles"}, numberTables...) {
		if n := len(sections[table]); n != 2 {
			t.Errorf("the archive has %d rows of %s, want one of each number", n, table)
		}
	}

	// The database fails in the middle of the erasure.
	for _, sql := range []string{
		`CREATE FUNCTION fail_erasure() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'the test stops here'; END $$`,
		`CREATE TRIGGER fail_erasure BEFORE DELETE ON ussd_push_actions EXECUTE FUNCTION fail_erasure()`,
	} {
		if _, err := w.db.Pool().Exec(ctx, sql); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := w.svc.Erase(ctx, w.a.admin, person); err == nil {
		t.Fatal("the erasure did not stop")
	}
	if gone, left := w.number(w.a, `SELECT count(*) FROM sms_messages`), w.number(w.a, `SELECT count(*) FROM analytics_text_events`); gone != 1 || left != 3 {
		t.Fatalf("%d messages and %d events are left, want an erasure that stopped between them", gone, left)
	}
	if _, err := w.db.Pool().Exec(ctx, `DROP TRIGGER fail_erasure ON ussd_push_actions`); err != nil {
		t.Fatal(err)
	}

	erased, err := w.svc.Erase(ctx, w.a.admin, person)
	if err != nil || len(erased.Erased) != 4 || erased.Erased[3] != (dsr.StoreCount{Store: "text_channel_profiles", Rows: 2}) {
		t.Fatalf("the repeated erasure is %+v, %v; want the rest, and the profiles last", erased.Erased, err)
	}
	for _, table := range append([]string{"text_channel_profiles"}, numberTables...) {
		if n := w.number(w.a, `SELECT count(*) FROM `+table); n != 1 {
			t.Errorf("%s has %d rows, want that of the neighbour", table, n)
		}
	}
	if again, err := w.svc.Erase(ctx, w.a.admin, person); err != nil || !again.AlreadyErased {
		t.Errorf("a further erasure is %+v, %v", again, err)
	}
}

// The SMS an app sent to a person are exported and erased when the request
// names the person by the number, and nobody else's. The archive names each
// message without the sealed text. The institution's identity of the person
// leads to no number before a session has linked the two.
//
// Verifies: SEC-162, USSD-038.
func TestNumber_ExportAndErase_SEC_162(t *testing.T) {
	w := newWorld(t)
	ctx := context.Background()
	const number, neighbour = "+251911000001", "+251911000002"
	person := dsr.Subject{Kind: dsr.KindEndUser, ID: number, AppID: w.a.app}
	_, err := w.svc.Erase(ctx, w.a.admin, person)
	wantCode(t, err, plxerr.SubjectNotFound)

	w.seedEndUser(w.a, "customer-1", 1, w.a.env)
	w.seedMessage(w.a, number, "queued")
	w.seedMessage(w.a, number, "sent")
	w.seedMessage(w.a, neighbour, "sent")
	admin := auth.Principal{Identity: w.b.admin.Identity, OrganizationID: w.b.org, Permissions: []auth.Permission{auth.USSDManage}}
	if _, err := w.keys.RotateChannelKey(ctx, admin, w.b.app); err != nil {
		t.Fatal(err)
	}
	w.seedMessage(w.b, number, "sent")

	archive, err := w.svc.Export(ctx, w.a.admin, person)
	if err != nil {
		t.Fatal(err)
	}
	text := string(archive.JSON)
	if archive.Rows != 2 || strings.Count(text, `"template": "receipt"`)+strings.Count(text, `"template":"receipt"`) != 2 {
		t.Errorf("the archive has %d rows, want the two messages", archive.Rows)
	}
	if strings.Contains(text, "sealed") || strings.Contains(strings.ToLower(text), "hash") {
		t.Error("the archive has the sealed text or the hash of the number")
	}
	if archive, err := w.svc.Export(ctx, w.a.admin, dsr.Subject{Kind: dsr.KindEndUser, ID: "customer-1", AppID: w.a.app}); err != nil || archive.Rows != 1 {
		t.Errorf("the identity leads to %d rows, %v; want the one record", archive.Rows, err)
	}

	erased, err := w.svc.Erase(ctx, w.a.admin, person)
	if err != nil || len(erased.Erased) != 1 || erased.Erased[0] != (dsr.StoreCount{Store: "sms_messages", Rows: 2}) {
		t.Fatalf("the erasure is %+v, %v", erased.Erased, err)
	}
	if again, err := w.svc.Erase(ctx, w.a.admin, person); err != nil || !again.AlreadyErased {
		t.Errorf("a second erasure is %+v, %v", again, err)
	}
	if a, b := w.number(w.a, `SELECT count(*) FROM sms_messages`), w.number(w.b, `SELECT count(*) FROM sms_messages`); a != 1 || b != 1 {
		t.Errorf("%d and %d messages are left, want those of the neighbour and of the other organisation", a, b)
	}
	if n := w.number(w.a, `SELECT (SELECT count(*) FROM audit_log a WHERE strpos(a::text, $1) > 0) + (SELECT count(*) FROM dsr_requests r WHERE strpos(r::text, $1) > 0)
		+ (SELECT count(*) FROM dsr_tombstones d WHERE strpos(d::text, $1) > 0)`, number[1:]); n != 0 {
		t.Errorf("%d records of the requests have the number", n)
	}
}
