// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging_test

import (
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/messaging/keyring"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
)

// The people of these tests. Their numbers are in no output.
const (
	ownNumber   = "+251911223344"
	otherNumber = "+251922334455"
	amount      = "8761.50"
)

// project is the conformance project of the text runtime with templates.
func project(t *testing.T, messagingOfApp string) fstest.MapFS {
	t.Helper()
	dir := os.DirFS(filepath.Join("..", "..", "..", "schema", "testdata", "documents", "state"))
	m := fstest.MapFS{}
	err := fs.WalkDir(dir, ".", func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err //nolint:wrapcheck // a test
		}
		data, err := fs.ReadFile(dir, p)
		m[p] = &fstest.MapFile{Data: data}
		return err //nolint:wrapcheck // a test
	})
	if err != nil {
		t.Fatal(err)
	}
	merge(t, m, "app.json", `{"minRuntimeVersion": "0.5.0", "supportedLocales": ["en", "am"], "capabilities": {"messaging": `+messagingOfApp+`}}`)
	merge(t, m, "plugins/notes/plugin.json", `{"capabilities": {"messaging": ["sms", "sms.anyRecipient"]}, "smsTemplates": [
		{"id": "01f0c450-6c00-7000-8000-000000000801", "key": "receipt", "description": "After a payment",
		 "params": [{"id": "01f0c450-6c00-7000-8000-000000000811", "name": "amount", "type": "string", "required": true}],
		 "text": {"$t": "01f0c450-6c00-7000-8000-000000000702", "args": {"amount": {"$expr": "params.amount"}}}},
		{"id": "01f0c450-6c00-7000-8000-000000000802", "key": "code",
		 "params": [{"id": "01f0c450-6c00-7000-8000-000000000812", "name": "code", "type": "string", "required": true, "sensitive": true}],
		 "text": {"$expr": "\"Code \" + params.code"}},
		{"id": "01f0c450-6c00-7000-8000-000000000803", "key": "hello", "text": "Welcome"}
	]}`)
	for name, text := range map[string]string{
		"translations/keys.json": `{"id": "01f0c450-6c00-7000-8000-000000000700", "kind": "translationKeys", "schemaVersion": "1.0.0", "keys": [
			{"id": "01f0c450-6c00-7000-8000-000000000702", "key": "receipt.text", "description": "Receipt", "args": [{"name": "amount", "type": "string"}]}]}`,
		"translations/en.json": `{"id": "01f0c450-6c00-7000-8000-000000000710", "kind": "translations", "schemaVersion": "1.0.0", "locale": "en",
			"messages": {"01f0c450-6c00-7000-8000-000000000702": "Paid {amount}"}}`,
		"translations/am.json": `{"id": "01f0c450-6c00-7000-8000-000000000711", "kind": "translations", "schemaVersion": "1.0.0", "locale": "am",
			"messages": {"01f0c450-6c00-7000-8000-000000000702": "ተከፍሏል {amount}"}}`,
	} {
		m[name] = &fstest.MapFile{Data: []byte(text)}
	}
	return m
}

// merge sets members of a document.
func merge(t *testing.T, m fstest.MapFS, file, with string) {
	t.Helper()
	doc := map[string]any{}
	if err := json.Unmarshal(m[file].Data, &doc); err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal([]byte(with), &doc); err != nil {
		t.Fatal(err)
	}
	data, err := json.Marshal(doc)
	if err != nil {
		t.Fatal(err)
	}
	m[file] = &fstest.MapFile{Data: data}
}

// documents serves the project for every snapshot.
type documents struct{ fsys fstest.MapFS }

func (d documents) SourceFiles(context.Context, pgx.Tx, string, []string) (fstest.MapFS, error) {
	return d.fsys, nil
}

// noSettings is never asked in these tests.
type noSettings struct{ runtimes.Settings }

// operator is the simulated operator as the sender reaches it. fail is asked
// before each hand-over.
type operator struct {
	*sim.Adapter

	mu    sync.Mutex
	fail  func(attempt int) error
	calls int
	dedup bool
}

func (o *operator) SendSMS(ctx context.Context, _ string, m adapter.SMS) (string, error) {
	o.mu.Lock()
	o.calls++
	n, fail := o.calls, o.fail
	o.mu.Unlock()
	if fail != nil {
		if err := fail(n); err != nil {
			return "", err
		}
	}
	return o.Adapter.SendSMS(ctx, m) //nolint:wrapcheck // a test
}

func (o *operator) Deduplicates(string) bool { return o.dedup }

// reports gives the reports of the operator to a sender, as the ussd role
// does.
type reports struct {
	adapter.Handler

	sender *messaging.Sender
}

func (r reports) HandleDelivery(ctx context.Context, d adapter.DeliveryReport) error {
	return r.sender.Report(ctx, d.Adapter, d) //nolint:wrapcheck // a test
}

// world is an app with a release in production, a connection and a device.
type world struct {
	*governancetest.World

	t        *testing.T
	ctx      context.Context
	svc      *messaging.Service
	sender   *messaging.Sender
	operator *operator
	keys     keyring.Keys
	limits   limits.Set
	adapter  string
	device   string
	// claims are those of the token "user", and setting is smsAnyRecipient.
	claims  map[string]any
	setting string
}

func (w *world) scope() messaging.Scope {
	return messaging.Scope{Organization: w.Org, App: w.App, Environment: w.Envs["production"]}
}

func newWorld(t *testing.T) *world { return worldOf(t, `["sms", "sms.anyRecipient"]`) }

func worldOf(t *testing.T, messagingOfApp string) *world {
	t.Helper()
	base := governancetest.New(t)
	w := &world{
		World: base, t: t, ctx: context.Background(), limits: limits.Defaults(), setting: "approval", device: base.NewID(t),
		claims: map[string]any{"phone_number": ownNumber, "phone_number_verified": true},
		keys:   keyring.Keys{DB: base.DB, Crypter: base.Signer},
	}
	keys, err := runtimes.New(runtimes.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Settings: noSettings{}, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := keys.RotateChannelKey(w.ctx, w.Owner, w.App); err != nil {
		t.Fatal(err)
	}
	fsys := project(t, messagingOfApp)
	bundles := w.release(fsys)
	w.svc, err = messaging.New(messaging.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Counter: cache.NewMemory(w.Clock), Keys: w.keys, Documents: documents{fsys}, Now: w.Clock,
		Limits:       func(context.Context, pgx.Tx, messaging.Scope) (limits.Set, error) { return w.limits, nil },
		AnyRecipient: func(context.Context, messaging.Scope) (string, error) { return w.setting, nil },
		Claims: func(_ context.Context, _ messaging.Device, token string) (map[string]any, error) {
			if token != "user" {
				return nil, plxerr.New(plxerr.UserTokenInvalid, "the token is not valid") //nolint:wrapcheck // a test
			}
			return w.claims, nil
		},
		Bundle: func(_ context.Context, hash []byte) ([]byte, error) { return bundles[string(hash)], nil },
	})
	if err != nil {
		t.Fatal(err)
	}
	w.connect(base)
	w.operator = &operator{Adapter: sim.New(adapter.Config{ID: w.adapter, Now: w.Clock})}
	w.sender = w.newSender(w.DB)
	w.operator.Attach(reports{sender: w.sender})
	return w
}

func (w *world) newSender(db *storage.DB) *messaging.Sender {
	w.t.Helper()
	s, err := messaging.NewSender(messaging.SenderOptions{DB: db, Keys: w.keys, Adapters: w.operator, Now: w.Clock, Jitter: func() float64 { return 0 }})
	if err != nil {
		w.t.Fatal(err)
	}
	return s
}

// connect configures the operator and lets production send through it.
func (w *world) connect(base *governancetest.World) {
	w.t.Helper()
	svc, err := connections.New(connections.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, AllowSimulator: true, Now: w.Clock, Limits: base.Limits})
	if err != nil {
		w.t.Fatal(err)
	}
	c, err := svc.Create(w.ctx, w.Owner, "simulator", connections.Settings{Name: "Operator"})
	if err != nil {
		w.t.Fatal(err)
	}
	w.adapter = c.Adapter.ID
	if _, err := w.svc.UpdateSettings(w.ctx, w.Owner, messaging.Settings{App: w.App, Environment: w.Envs["production"], Adapter: w.adapter, Sender: "Demo", FromDevices: true}); err != nil {
		w.t.Fatal(err)
	}
}

// release compiles the project and puts it in production as release 1, with
// the plugin in version 3. It returns the bundles by hash.
func (w *world) release(fsys fstest.MapFS) map[string][]byte {
	w.t.Helper()
	res := compiler.Compile(fsys, compiler.DefaultOptions())
	if res.App == nil || len(res.Plugins) != 1 {
		for _, d := range res.Diagnostics {
			w.t.Log(d.String())
		}
		w.t.Fatal("the project does not compile")
	}
	bundles := map[string][]byte{string(res.App.Hash[:]): res.App.Data, string(res.Plugins[0].Hash[:]): res.Plugins[0].Data}
	org, app, env := storage.MustUUID(w.Org), storage.MustUUID(w.App), storage.MustUUID(w.Envs["production"])
	release, snapshot := storage.MustUUID(w.NewID(w.t)), storage.MustUUID(w.NewID(w.t))
	err := w.Tx(w.ctx, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		version := func(key string, number int64, hash [sha256.Size]byte) (dbgen.PluginVersion, error) {
			return q.InsertPluginVersion(ctx, dbgen.InsertPluginVersionParams{
				ID: storage.MustUUID(w.NewID(w.t)), OrganizationID: org, AppID: app, PluginKey: key, Version: number, BundleSha256: hash[:], BundleSize: 1,
				RequiredFeatures: []string{}, Signature: []byte{1}, KeyID: "k", Algorithm: "a", EnvironmentID: env, SourceSnapshotID: snapshot,
				Sources: []pgtype.UUID{snapshot}, PublishedByKind: "user", PublishedByID: "1", PublishedBy: "Owner",
			})
		}
		a, err := version("", 1, res.App.Hash)
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		p, err := version("notes", 3, res.Plugins[0].Hash)
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		if _, err := q.InsertRelease(ctx, dbgen.InsertReleaseParams{
			ID: release, OrganizationID: org, AppID: app, EnvironmentID: env, Sequence: 1, AppVersionID: a.ID, RequiredFeatures: []string{},
			Size: 1, CreatedByKind: "user", CreatedByID: "1", CreatedBy: "Owner",
		}); err != nil {
			return err //nolint:wrapcheck // a test
		}
		for _, sql := range []struct {
			text string
			args []any
		}{
			{`INSERT INTO release_versions (release_id, organization_id, plugin_version_id) VALUES ($1, $2, $3), ($1, $2, $4)`, []any{release, org, a.ID, p.ID}},
			{`UPDATE channels SET release_sequence = 1 WHERE environment_id = $1`, []any{env}},
			{`INSERT INTO devices (id, organization_id, app_id, environment_id, platform, secret_hash) VALUES ($1, $2, $3, $4, 'android', '\x01')`, []any{w.device, org, app, env}},
		} {
			tag, err := tx.Exec(ctx, sql.text, sql.args...)
			if err != nil {
				return err //nolint:wrapcheck // a test
			}
			if tag.RowsAffected() == 0 {
				return errors.New("a statement of the fixture changed nothing")
			}
		}
		return nil
	})
	if err != nil {
		w.t.Fatal(err)
	}
	return bundles
}

// fromDevice is a request of the device that is allowed.
func (w *world) fromDevice(key string) messaging.DeviceMessage {
	return messaging.DeviceMessage{
		Device: messaging.Device{Scope: w.scope(), ID: w.device}, Plugin: "notes", Version: 3, Template: "receipt",
		Params: []byte(`{"amount": "` + amount + `"}`), IdempotencyKey: key, UserToken: "user",
	}
}

// send queues a message of the device.
func (w *world) send(key string) string {
	w.t.Helper()
	id, err := w.svc.SendFromDevice(w.ctx, w.fromDevice(key))
	if err != nil {
		w.t.Fatal(err)
	}
	return id
}

// pass runs the sender once.
func (w *world) pass() {
	w.t.Helper()
	if _, err := w.sender.Pass(w.ctx); err != nil {
		w.t.Fatal(err)
	}
}

// row is what the database has of a message.
type row struct {
	State, Reason, ProviderID string
	Attempts                  int
	Body                      bool
}

func (w *world) row(id string) row {
	w.t.Helper()
	var r row
	err := w.Tx(w.ctx, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT state, reason, provider_id, attempts, sealed IS NOT NULL FROM sms_messages WHERE id = $1`, id).
			Scan(&r.State, &r.Reason, &r.ProviderID, &r.Attempts, &r.Body) //nolint:wrapcheck // a test
	})
	if err != nil {
		w.t.Fatal(err)
	}
	return r
}

// exec runs a statement and returns how many rows it changed.
func (w *world) exec(sql string, args ...any) (int64, error) {
	var n int64
	err := w.Tx(w.ctx, func(ctx context.Context, tx pgx.Tx) error {
		tag, err := tx.Exec(ctx, sql, args...)
		n = tag.RowsAffected()
		return err //nolint:wrapcheck // a test
	})
	return n, err //nolint:wrapcheck // a test
}

// wantClean fails when a text that others may read holds a number or what was
// written. It does not show the text.
func wantClean(t *testing.T, what, text string) {
	t.Helper()
	for _, secret := range []string{ownNumber, ownNumber[1:], otherNumber, otherNumber[1:], amount} {
		if strings.Contains(text, secret) {
			t.Errorf("%s holds a number or the text of a message", what)
		}
	}
}

// wantCode checks the code of a refusal and that it shows nothing.
func wantCode(t *testing.T, what string, err error, want plxerr.Code) {
	t.Helper()
	if err == nil {
		t.Errorf("%s was accepted, want %s", what, want)
		return
	}
	if got, _ := plxerr.CodeOf(err); got != want {
		t.Errorf("%s: %v, want %s", what, err, want)
	}
	wantClean(t, "the refusal of "+what, err.Error())
}

// stored is everything the database keeps outside the sealed column that
// names a message: its rows and the audit log.
func (w *world) stored() string {
	w.t.Helper()
	var out string
	err := w.Tx(w.ctx, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT coalesce((SELECT string_agg(m::text, E'\n') FROM sms_messages m), '') || coalesce((SELECT string_agg(a::text, E'\n') FROM audit_log a), '')`).Scan(&out) //nolint:wrapcheck // a test
	})
	if err != nil {
		w.t.Fatal(err)
	}
	return out
}

// session returns the messages of a text session in production.
func (w *world) session(capabilities ...schema.MessagingCapability) *messaging.SessionMessages {
	return messaging.ForSession(w.svc, messaging.Session{
		Scope: w.scope(), Channel: messaging.ChannelUSSD, Number: ownNumber,
		Capabilities: func(string) []schema.MessagingCapability { return capabilities },
	})
}

// list returns the records of production.
func (w *world) list() []messaging.Record {
	w.t.Helper()
	out, err := w.svc.List(w.ctx, w.Viewer, w.App, w.Envs["production"], storage.Cursor{}, 100)
	if err != nil {
		w.t.Fatal(err)
	}
	return out
}

// audited returns the entries of the messages that were queued.
func (w *world) audited() []governancetest.AuditRow { return w.Audit(w.t, audit.SMSQueued) }

// later moves the clock.
func (w *world) later(d time.Duration) { w.Now = w.Now.Add(d) }
