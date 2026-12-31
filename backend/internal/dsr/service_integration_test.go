// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package dsr_test

import (
	"context"
	"crypto/rand"
	"encoding/json"
	"errors"
	"strconv"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/dsr"
	"github.com/nightCode42/plux3/backend/internal/inapp"
	messagekeys "github.com/nightCode42/plux3/backend/internal/messaging/keyring"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/uuid7"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/keyring"
)

// ids adapts the UUID generator to the identifier interface of the service.
type ids struct{ g *uuid7.Generator }

func (i ids) New() (string, error) {
	u, err := i.g.New()
	if err != nil {
		return "", err //nolint:wrapcheck // a test
	}
	return u.String(), nil
}

// tenant is an organisation with an app, an environment and an administrator.
type tenant struct {
	org, app, env string
	admin         auth.Principal
}

// world is a database with two organisations and a service whose export
// limit a test can change.
type world struct {
	t      *testing.T
	db     *storage.DB
	svc    *dsr.Service
	ids    ids
	budget int64
	a, b   tenant
	// users is the store the records of the end users are in, and keys makes
	// the text-channel keys it seals them under.
	users *userdata.Hosted
	// options are those of svc, for a test that changes one.
	options dsr.Options
	keys    *runtimes.Service
}

// noSettings stands for the security settings, which no key depends on here.
type noSettings struct{ runtimes.Settings }

// ring gives the store the data keys as a server runtime has them.
type ring struct {
	db      *storage.DB
	crypter signing.Crypter
}

func (r ring) UserDataKey(ctx context.Context, organization, app string) (key []byte, id string, err error) {
	err = r.db.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		keys, err := keyring.Keys(ctx, dbgen.New(tx), r.crypter, app)
		if err == nil && len(keys) == 0 {
			err = errors.New("the app has no text-channel key")
		}
		if err == nil {
			key, id = keys[len(keys)-1].Secret, keys[len(keys)-1].ID
		}
		return err //nolint:wrapcheck // a test
	})
	return key, id, err //nolint:wrapcheck // a test
}

func (r ring) OpenUserDataKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	var out []byte
	return out, r.db.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error { //nolint:wrapcheck // a test
		keys, err := keyring.Keys(ctx, dbgen.New(tx), r.crypter, app)
		for _, k := range keys {
			if k.ID == id {
				out = k.Secret
			}
		}
		return err //nolint:wrapcheck // a test
	})
}

func newWorld(t *testing.T) *world {
	t.Helper()
	g := ids{g: uuid7.NewGenerator(time.Now, rand.Reader)}
	w := &world{t: t, db: storagetest.Open(t), ids: g, budget: limits.Defaults().Get(limits.DsrExportBytes)}
	signer, err := signing.NewFile(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	w.keys, err = runtimes.New(runtimes.Options{DB: w.db, Audit: audit.NewLog(g, nil), IDs: g, Crypter: signer, Settings: noSettings{}})
	if err != nil {
		t.Fatal(err)
	}
	if w.users, err = userdata.New(userdata.Options{DB: w.db, Keys: ring{db: w.db, crypter: signer}, Limits: func(context.Context, string, string) (limits.Set, error) { return limits.Defaults(), nil }}); err != nil {
		t.Fatal(err)
	}
	w.options = dsr.Options{
		DB: w.db, Audit: audit.NewLog(g, nil), IDs: g,
		Limits: func(context.Context, pgx.Tx, string) (limits.Set, error) {
			return limits.Defaults().Tighten(limits.DsrExportBytes, limits.ScopeOrganization, w.budget)
		},
		NumberHash: func(ctx context.Context, q *dbgen.Queries, _, app, number string) ([]byte, error) {
			return messagekeys.NumberHash(ctx, q, signer, app, number)
		},
		PersonHash: func(ctx context.Context, q *dbgen.Queries, _, app, person string) ([]byte, error) {
			return inapp.PersonHash(ctx, q, signer, app, person)
		},
		UserData: userdata.NewSubjects(func(ctx context.Context, q *dbgen.Queries, _, app string) ([]userdata.Key, error) {
			return keyring.Keys(ctx, q, signer, app)
		}),
	}
	if w.svc, err = dsr.NewService(w.options); err != nil {
		t.Fatal(err)
	}
	w.a, w.b = w.tenant("acme"), w.tenant("globex")
	return w
}

func (w *world) id() string {
	w.t.Helper()
	s, err := w.ids.New()
	if err != nil {
		w.t.Fatal(err)
	}
	return s
}

func (w *world) exec(org, sql string, args ...any) {
	w.t.Helper()
	err := w.db.InTx(context.Background(), storage.Tenant{OrganizationID: org}, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, sql, args...)
		return err //nolint:wrapcheck // a test
	})
	if err != nil {
		w.t.Fatalf("%s: %v", sql, err)
	}
}

// tenant creates an organisation with an app and an environment.
func (w *world) tenant(key string) tenant {
	w.t.Helper()
	x := tenant{org: w.id(), app: w.id(), env: w.id()}
	if _, err := w.db.Pool().Exec(context.Background(), `INSERT INTO organizations (id, key, name) VALUES ($1, $2, $2)`, storage.MustUUID(x.org), key); err != nil {
		w.t.Fatal(err)
	}
	w.exec(x.org, `INSERT INTO apps (id, organization_id, key, name) VALUES ($1, $2, 'demo', 'Demo')`, storage.MustUUID(x.app), storage.MustUUID(x.org))
	w.exec(x.org, `INSERT INTO environments (id, organization_id, app_id, key, name, production) VALUES ($1, $2, $3, 'production', 'Production', true)`,
		storage.MustUUID(x.env), storage.MustUUID(x.org), storage.MustUUID(x.app))
	x.admin = auth.Principal{
		Identity:       auth.Identity{Kind: auth.KindSystem, ID: "dsr-test", SecondFactor: true},
		OrganizationID: x.org,
		Permissions:    []auth.Permission{auth.DSRManage},
	}
	return x
}

// seedDevice puts a row into every store keyed by a device and returns its ID.
func (w *world) seedDevice(x tenant) string {
	w.t.Helper()
	d := w.id()
	o, a, e, dev := storage.MustUUID(x.org), storage.MustUUID(x.app), storage.MustUUID(x.env), storage.MustUUID(d)
	w.exec(x.org, `INSERT INTO devices (id, organization_id, app_id, environment_id, platform, secret_hash) VALUES ($1, $2, $3, $4, 'android', '\x00')`, dev, o, a, e)
	w.exec(x.org, `INSERT INTO device_tokens (id, organization_id, device_id, secret_hash, expires_at) VALUES ($1, $2, $3, $4, now() + interval '1 hour')`,
		storage.MustUUID(w.id()), o, dev, []byte(d))
	w.exec(x.org, `INSERT INTO device_bundles (device_id, organization_id, plugin_key, bundle_sha256) VALUES ($1, $2, 'home', '\x01')`, dev, o)
	group := storage.MustUUID(w.id())
	w.exec(x.org, `INSERT INTO error_groups (id, organization_id, app_id, release_sequence, fingerprint, code, plugin_key, route, node_path, frames, fatal, first_seen, last_seen)
		VALUES ($1, $2, $3, 1, $4, 'PLX-4020', 'home', '/', '/', '', false, now(), now())`, group, o, a, d)
	w.exec(x.org, `INSERT INTO error_group_devices (group_id, organization_id, device_id) VALUES ($1, $2, $3)`, group, o, dev)
	session := storage.MustUUID(w.id())
	w.exec(x.org, `INSERT INTO dev_sessions (id, organization_id, app_id, environment_id, environment_key, created_by_user, created_by_kind, created_by_id, created_by, created_at, expires_at, last_activity_at)
		VALUES ($1, $2, $3, $4, 'development', 'u', 'user', 'u', 'U', now(), now() + interval '1 hour', now())`, session, o, a, e)
	w.exec(x.org, `INSERT INTO dev_session_devices (id, organization_id, session_id, device_id, dpop_thumbprint, paired_at) VALUES ($1, $2, $3, $4, 'jkt', now())`,
		storage.MustUUID(w.id()), o, session, d)
	w.exec(x.org, `INSERT INTO device_sca_keys (device_id, organization_id, public_key, jkt, key_storage, attestation_provider) VALUES ($1, $2, '\x02', 'jkt', 'hardware', 'none')`, dev, o)
	w.exec(x.org, `INSERT INTO device_request_keys (device_id, organization_id, public_key, jkt, key_storage, attestation_provider) VALUES ($1, $2, '\x02', 'jkt', 'hardware', 'none')`, dev, o)
	w.seedApproval(x, dev, []byte(d)[4:])
	w.exec(x.org, `INSERT INTO device_push_tokens (device_id, organization_id, app_id, environment_id, provider, ciphertext, wrapped_key, key_id) VALUES ($1, $2, $3, $4, 'fcm', '\x03', '\x04', 'k1')`, dev, o, a, e)
	w.exec(x.org, `INSERT INTO session_replays (id, organization_id, app_id, environment_id, device_id, started_at, duration_ms, event_count, bytes, events, created_at, expires_at)
		VALUES ($1, $2, $3, $4, $5, now(), 1, 1, 2, '[]', now(), now() + interval '1 day')`, storage.MustUUID(w.id()), o, a, e, dev)
	w.exec(x.org, `INSERT INTO telemetry_events (id, organization_id, app_id, environment_id, device_id, name, time) VALUES ($1, $2, $3, $4, $5, 'open', now())`,
		storage.MustUUID(w.id()), o, a, e, dev)
	w.exec(x.org, `INSERT INTO analytics_events (id, organization_id, app_id, environment_id, device_id, name, time) VALUES ($1, $2, $3, $4, $5, 'open', now())`,
		storage.MustUUID(w.id()), o, a, e, dev)
	return d
}

// seedApproval records that a person is signed in on a device and declined an
// action on it.
func (w *world) seedApproval(x tenant, device pgtype.UUID, person []byte) {
	w.t.Helper()
	w.exec(x.org, `INSERT INTO device_end_users (device_id, organization_id, app_id, environment_id, person_hash, proven_until) VALUES ($1, $2, $3, $4, $5, now())`,
		device, x.org, x.app, x.env, person)
	w.exec(x.org, `INSERT INTO inapp_approvals (id, organization_id, app_id, environment_id, person_hash, action_hash, data_source, operation, sealed, challenge, state, device_id, created_at, expires_at)
		VALUES ($1, $2, $3, $4, $5, $5, 'core', 'transfer', 'sealed text', $5, 'declined', $6, now(), now() + interval '5 minutes')`,
		w.id(), x.org, x.app, x.env, person, device)
}

// seedUser puts a row into every store keyed by a pseudonymous user.
func (w *world) seedUser(x tenant) string {
	w.t.Helper()
	u := w.id()
	o, user := storage.MustUUID(x.org), storage.MustUUID(u)
	if _, err := w.db.Pool().Exec(context.Background(), `INSERT INTO users (id, email, display_name) VALUES ($1, $2, 'Pat')`, user, u+"@example.test"); err != nil {
		w.t.Fatal(err)
	}
	w.exec(x.org, `INSERT INTO notifications (id, organization_id, user_id, event_id, event_type, title, body) VALUES ($1, $2, $3, $4, 'release.published', 't', 'b')`,
		storage.MustUUID(w.id()), o, user, storage.MustUUID(w.id()))
	w.exec(x.org, `INSERT INTO notification_subscriptions (id, organization_id, subject_kind, subject_id, event_type) VALUES ($1, $2, 'user', $3, 'release.published')`,
		storage.MustUUID(w.id()), o, user)
	return u
}

// count returns the rows of the organisation's table whose column equals id.
func (w *world) count(x tenant, table, column, id string) int {
	w.t.Helper()
	var n int
	err := w.db.InTx(context.Background(), storage.Tenant{OrganizationID: x.org}, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, "SELECT count(*) FROM "+table+" WHERE "+column+" = $1", storage.MustUUID(id)).Scan(&n) //nolint:gosec // fixed test identifiers
	})
	if err != nil {
		w.t.Fatal(err)
	}
	return n
}

// deviceTables are the stores a device is erased from, with their key column.
var deviceTables = map[string]string{
	"telemetry_events": "device_id", "analytics_events": "device_id", "session_replays": "device_id", "device_push_tokens": "device_id",
	"device_end_users": "device_id", "inapp_approvals": "device_id",
	"device_sca_keys": "device_id", "device_request_keys": "device_id", "device_tokens": "device_id", "device_bundles": "device_id", "error_group_devices": "device_id", "dev_session_devices": "device_id", "devices": "id",
}

// userTables are the stores a user is erased from, with their key column.
var userTables = map[string]string{"notifications": "user_id", "notification_subscriptions": "subject_id"}

func (w *world) assertRows(x tenant, tables map[string]string, id string, want int) {
	w.t.Helper()
	for table, column := range tables {
		if got := w.count(x, table, column, id); got != want {
			w.t.Errorf("%s holds %d rows of the subject, want %d", table, got, want)
		}
	}
}

func (w *world) exportSections(p auth.Principal, s dsr.Subject) map[string][]json.RawMessage {
	w.t.Helper()
	out, err := w.svc.Export(context.Background(), p, s)
	if err != nil {
		w.t.Fatalf("Export: %v", err)
	}
	var doc struct {
		Sections map[string][]json.RawMessage `json:"sections"`
	}
	if err := json.Unmarshal(out.JSON, &doc); err != nil {
		w.t.Fatal(err)
	}
	return doc.Sections
}

func wantCode(t *testing.T, err error, want plxerr.Code) {
	t.Helper()
	if got, _ := plxerr.CodeOf(err); got != want {
		t.Fatalf("error = %v (code %v), want code %v", err, got, want)
	}
}

// TestExport_EveryStoreOfADeviceAndAUser_SEC_162 checks that an export holds
// one section per store with exactly the subject's rows.
//
// Verifies: SEC-162.
func TestExport_EveryStoreOfADeviceAndAUser_SEC_162(t *testing.T) {
	w := newWorld(t)
	device, user := w.seedDevice(w.a), w.seedUser(w.a)
	w.seedDevice(w.a)

	sections := w.exportSections(w.a.admin, dsr.Subject{Kind: dsr.KindDevice, ID: device})
	for table := range deviceTables {
		if len(sections[table]) != 1 {
			t.Errorf("section %s has %d documents, want 1", table, len(sections[table]))
		}
	}
	sections = w.exportSections(w.a.admin, dsr.Subject{Kind: dsr.KindUser, ID: user})
	for table := range userTables {
		if len(sections[table]) != 1 {
			t.Errorf("section %s has %d documents, want 1", table, len(sections[table]))
		}
	}
}

// TestErase_RemovesEverythingAndLeavesTombstones_SEC_162 checks that an
// erasure empties every mapped store of the subject, leaves the other
// subjects alone and records a tombstone per store.
//
// Verifies: SEC-162.
func TestErase_RemovesEverythingAndLeavesTombstones_SEC_162(t *testing.T) {
	w := newWorld(t)
	device, other := w.seedDevice(w.a), w.seedDevice(w.a)
	user, otherUser := w.seedUser(w.a), w.seedUser(w.a)

	for _, c := range []struct {
		s      dsr.Subject
		other  string
		tables map[string]string
	}{
		{dsr.Subject{Kind: dsr.KindDevice, ID: device}, other, deviceTables},
		{dsr.Subject{Kind: dsr.KindUser, ID: user}, otherUser, userTables},
	} {
		got, err := w.svc.Erase(context.Background(), w.a.admin, c.s)
		if err != nil {
			t.Fatalf("Erase(%s): %v", c.s.Kind, err)
		}
		if len(got.Erased) != len(c.tables) || got.RequestID == "" {
			t.Fatalf("Erase(%s) = %+v, want %d stores", c.s.Kind, got, len(c.tables))
		}
		w.assertRows(w.a, c.tables, c.s.ID, 0)
		w.assertRows(w.a, c.tables, c.other, 1)

		req, err := w.svc.Get(context.Background(), w.a.admin, got.RequestID)
		if err != nil {
			t.Fatal(err)
		}
		if req.Action != "erase" || len(req.Tombstones) != len(c.tables) || req.SubjectHash == "" {
			t.Errorf("request = %+v, want an erasure with %d tombstones", req, len(c.tables))
		}
	}
}

// TestErase_IsIdempotent_SEC_162 checks that a second erasure changes
// nothing and reports the subject as already erased.
//
// Verifies: SEC-162.
func TestErase_IsIdempotent_SEC_162(t *testing.T) {
	w := newWorld(t)
	device := w.seedDevice(w.a)
	s := dsr.Subject{Kind: dsr.KindDevice, ID: device}
	if _, err := w.svc.Erase(context.Background(), w.a.admin, s); err != nil {
		t.Fatal(err)
	}
	again, err := w.svc.Erase(context.Background(), w.a.admin, s)
	if err != nil {
		t.Fatalf("second Erase: %v", err)
	}
	if !again.AlreadyErased || len(again.Erased) != 0 {
		t.Fatalf("second Erase = %+v, want AlreadyErased and nothing erased", again)
	}
	w.assertRows(w.a, deviceTables, device, 0)
}

// TestRequests_UnknownSubjectIsNotFound_SEC_162 checks PLX-8501 for a
// subject that never had data.
//
// Verifies: SEC-162.
func TestRequests_UnknownSubjectIsNotFound_SEC_162(t *testing.T) {
	w := newWorld(t)
	s := dsr.Subject{Kind: dsr.KindDevice, ID: w.id()}
	_, err := w.svc.Export(context.Background(), w.a.admin, s)
	wantCode(t, err, plxerr.SubjectNotFound)
	_, err = w.svc.Erase(context.Background(), w.a.admin, s)
	wantCode(t, err, plxerr.SubjectNotFound)
}

// TestRequests_RefuseAnotherOrganisation_SEC_162 checks that an
// administrator of one organisation can neither read nor erase a subject of
// another.
//
// Verifies: SEC-162.
func TestRequests_RefuseAnotherOrganisation_SEC_162(t *testing.T) {
	w := newWorld(t)
	device := w.seedDevice(w.a)
	s := dsr.Subject{Kind: dsr.KindDevice, ID: device}
	_, err := w.svc.Export(context.Background(), w.b.admin, s)
	wantCode(t, err, plxerr.SubjectNotFound)
	_, err = w.svc.Erase(context.Background(), w.b.admin, s)
	wantCode(t, err, plxerr.SubjectNotFound)
	w.assertRows(w.a, deviceTables, device, 1)
}

// TestRequests_NeedThePermission_SEC_162 checks that without dsr.manage
// nothing is exported or erased.
//
// Verifies: SEC-162.
func TestRequests_NeedThePermission_SEC_162(t *testing.T) {
	w := newWorld(t)
	device := w.seedDevice(w.a)
	s := dsr.Subject{Kind: dsr.KindDevice, ID: device}
	nobody := w.a.admin
	nobody.Permissions = nil
	noFactor := w.a.admin
	noFactor.SecondFactor = false
	if _, err := w.svc.Erase(context.Background(), noFactor, s); err == nil {
		t.Error("Erase without a second factor succeeded")
	}
	if _, err := w.svc.Export(context.Background(), nobody, s); err == nil {
		t.Error("Export without the permission succeeded")
	}
	if _, err := w.svc.Erase(context.Background(), nobody, s); err == nil {
		t.Error("Erase without the permission succeeded")
	}
	w.assertRows(w.a, deviceTables, device, 1)
}

// TestExport_RefusesPastTheLimit_SEC_162 checks that an archive over
// dsr.exportBytes is refused with PLX-1320 and not truncated.
//
// Verifies: SEC-162.
func TestExport_RefusesPastTheLimit_SEC_162(t *testing.T) {
	w := newWorld(t)
	device := w.seedDevice(w.a)
	w.budget = 64
	_, err := w.svc.Export(context.Background(), w.a.admin, dsr.Subject{Kind: dsr.KindDevice, ID: device})
	wantCode(t, err, plxerr.LimitExceeded)
}

// TestRequests_RejectMalformedSubjects_SEC_162 checks that an unknown kind
// or an identifier that is not a UUID is refused before any store is read.
//
// Verifies: SEC-162.
func TestRequests_RejectMalformedSubjects_SEC_162(t *testing.T) {
	w := newWorld(t)
	for _, s := range []dsr.Subject{
		{Kind: "team", ID: w.id()},
		{Kind: dsr.KindDevice, ID: "not-an-id"},
		{Kind: dsr.KindUser, ID: w.id(), AppID: w.a.app},
		{Kind: dsr.KindEndUser, ID: "", AppID: w.a.app},
		{Kind: dsr.KindEndUser, ID: "customer-1"},
	} {
		_, err := w.svc.Erase(context.Background(), w.a.admin, s)
		wantCode(t, err, plxerr.InvalidFormat)
	}
}

// seedEndUser keeps n records for a person in each of the environments of a
// tenant's app.
func (w *world) seedEndUser(x tenant, user string, n int, environments ...string) {
	w.t.Helper()
	admin := auth.Principal{Identity: x.admin.Identity, OrganizationID: x.org, Permissions: []auth.Permission{auth.USSDManage}}
	if _, err := w.keys.RotateChannelKey(context.Background(), admin, x.app); err != nil {
		w.t.Fatal(err)
	}
	for _, env := range environments {
		s, err := w.users.For(userdata.Scope{Organization: x.org, App: x.app, Environment: env, User: user})
		if err != nil {
			w.t.Fatal(err)
		}
		for i := range n {
			if _, err := s.Put(context.Background(), "wallet/notes", textrt.Record{Key: strconv.Itoa(i), Value: json.RawMessage(`"a note"`)}); err != nil {
				w.t.Fatal(err)
			}
		}
	}
}

// TestEndUser_ExportAndErase_SEC_162 checks that the records of an end user
// are exported and erased over all environments of the app, that both are
// recorded and audited without saying who the person is, and that nobody
// else is touched.
//
// Verifies: SEC-162, CHN-016.
func TestEndUser_ExportAndErase_SEC_162(t *testing.T) {
	w := newWorld(t)
	ctx := context.Background()
	const person, neighbour = "customer-4711", "customer-0815"
	subject := dsr.Subject{Kind: dsr.KindEndUser, ID: person, AppID: w.a.app}
	_, err := w.svc.Export(ctx, w.a.admin, subject)
	wantCode(t, err, plxerr.SubjectNotFound)

	staging := w.id()
	w.exec(w.a.org, `INSERT INTO environments (id, organization_id, app_id, key, name, production) VALUES ($1, $2, $3, 'staging', 'Staging', false)`,
		storage.MustUUID(staging), storage.MustUUID(w.a.org), storage.MustUUID(w.a.app))
	w.seedEndUser(w.a, person, 2, w.a.env, staging)
	w.seedEndUser(w.a, neighbour, 1, w.a.env)
	w.seedEndUser(w.b, person, 1, w.b.env)

	archive, err := w.svc.Export(ctx, w.a.admin, subject)
	if err != nil {
		t.Fatal(err)
	}
	var doc struct {
		Subject  struct{ Kind, ID, AppID string }
		Sections map[string][]struct {
			Collection, Key, EnvironmentID string
			Value                          string
		}
	}
	if err := json.Unmarshal(archive.JSON, &doc); err != nil {
		t.Fatal(err)
	}
	if doc.Subject.ID != person || doc.Subject.AppID != w.a.app || doc.Subject.Kind != "end_user" {
		t.Error("the archive does not say whose it is")
	}
	if records := doc.Sections["user_data"]; archive.Rows != 4 || len(records) != 4 || records[0].Value != "a note" || records[0].Collection != "wallet/notes" {
		t.Errorf("the archive has %d rows, want the 4 records opened", archive.Rows)
	}

	_, err = w.svc.Erase(ctx, w.b.admin, subject)
	wantCode(t, err, plxerr.SubjectNotFound)
	erased, err := w.svc.Erase(ctx, w.a.admin, subject)
	if err != nil || len(erased.Erased) != 1 || erased.Erased[0] != (dsr.StoreCount{Store: "user_data", Rows: 4}) {
		t.Fatalf("the erasure is %+v, %v", erased, err)
	}
	request, err := w.svc.Get(ctx, w.a.admin, erased.RequestID)
	if err != nil || request.Kind != dsr.KindEndUser || len(request.Tombstones) != 1 {
		t.Errorf("the request is %+v, %v", request, err)
	}
	again, err := w.svc.Erase(ctx, w.a.admin, subject)
	if err != nil || !again.AlreadyErased {
		t.Errorf("a second erasure is %+v, %v", again, err)
	}
	_, err = w.svc.Export(ctx, w.a.admin, subject)
	wantCode(t, err, plxerr.SubjectNotFound)
	if archive, err := w.svc.Export(ctx, w.a.admin, dsr.Subject{Kind: dsr.KindEndUser, ID: neighbour, AppID: w.a.app}); err != nil || archive.Rows != 1 {
		t.Errorf("another person has %d records, %v", archive.Rows, err)
	}
	if archive, err := w.svc.Export(ctx, w.b.admin, dsr.Subject{Kind: dsr.KindEndUser, ID: person, AppID: w.b.app}); err != nil || archive.Rows != 1 {
		t.Errorf("the person has %d records with another organisation, %v", archive.Rows, err)
	}

	var audited int
	if err := w.db.InTx(ctx, storage.Tenant{OrganizationID: w.a.org}, func(ctx context.Context, tx pgx.Tx) error {
		if err := tx.QueryRow(ctx, `SELECT count(*) FROM audit_log WHERE target_kind = 'data_subject_end_user' AND target_id = $1`, request.SubjectHash).Scan(&audited); err != nil {
			return err //nolint:wrapcheck // a test
		}
		var told int
		err := tx.QueryRow(ctx, `SELECT (SELECT count(*) FROM audit_log a WHERE strpos(a::text, $1) > 0) + (SELECT count(*) FROM dsr_requests r WHERE strpos(r::text, $1) > 0)
			+ (SELECT count(*) FROM dsr_tombstones d WHERE strpos(d::text, $1) > 0)`, person).Scan(&told)
		if told != 0 {
			t.Errorf("%d records of the requests say who the person is", told)
		}
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	if audited != 2 {
		t.Errorf("%d audit entries name the person's hash, want the export and the erasure", audited)
	}
}
