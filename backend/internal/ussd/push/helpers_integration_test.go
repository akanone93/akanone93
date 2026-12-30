// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push_test

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io/fs"
	"log/slog"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/messaging/keyring"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
)

// The people of these tests, and a parameter. They are in no output.
const (
	ownNumber    = "+251911223344"
	otherNumber  = "+251922334455"
	kenyanNumber = "+254712345678"
	amount       = "8761.50"
)

// demoBank is the registered name of the app.
const demoBank = "Demo Bank"

const page = "plugins/notes/pages/home.page.json"

// project is the conformance project of the text runtime on USSD. Its page
// takes an amount, and hidden excludes itself from the channel.
func project(t *testing.T) fstest.MapFS {
	t.Helper()
	dir := os.DirFS(filepath.Join("..", "..", "..", "..", "schema", "testdata", "documents", "state"))
	m := fstest.MapFS{}
	for _, name := range []string{"app.json", "plugins/notes/plugin.json", page} {
		data, err := fs.ReadFile(dir, name)
		if err != nil {
			t.Fatal(err)
		}
		m[name] = &fstest.MapFile{Data: data}
	}
	m["plugins/notes/pages/hidden.page.json"] = &fstest.MapFile{Data: bytes.Clone(m[page].Data)}
	merge(t, m, "app.json", `{"capabilities": {"messaging": ["sms", "ussd.push"]}}`)
	merge(t, m, "plugins/notes/plugin.json", `{"capabilities": {"messaging": ["ussd.push"]}, "channels": {"ussd": {"enabled": true}}}`)
	merge(t, m, page, `{"params": [{"id": "01f0c450-6c00-7000-8000-000000000811", "name": "amount", "type": "string", "required": true}]}`)
	merge(t, m, "plugins/notes/pages/hidden.page.json", `{"key": "hidden", "route": "hidden", "channels": {"ussd": {"exclude": true}}}`)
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

// consents are the people who agreed. It stands in for the profiles of the
// text channels.
type consents struct {
	mu     sync.Mutex
	agreed map[string]bool
}

func (c *consents) MayPush(_ context.Context, _ pgx.Tx, _ push.Scope, person string) (bool, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.agreed[person], nil
}

func (c *consents) set(person string, agreed bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.agreed[person] = agreed
}

// people knows one end user.
type people struct{}

func (people) NumberOf(_ context.Context, _ push.Scope, endUser string) (string, error) {
	if endUser != "customer-7" {
		return "", plxerr.New(plxerr.ResourceNotFound, "no such end user") //nolint:wrapcheck // a test
	}
	return ownNumber, nil
}

// operator is the simulated operator as the sender reaches it. fail is asked
// before each hand-over.
type operator struct {
	*sim.Adapter

	mu    sync.Mutex
	fail  func(attempt int) error
	calls int
}

func (o *operator) Push(ctx context.Context, _ string, p adapter.Push) (string, error) {
	o.mu.Lock()
	o.calls++
	n, fail := o.calls, o.fail
	o.mu.Unlock()
	if fail != nil {
		if err := fail(n); err != nil {
			return "", err
		}
	}
	return o.Adapter.Push(ctx, p) //nolint:wrapcheck // a test
}

// sessions stands in for the sessions of the ussd role: it shows first and
// keeps what it was asked to open under the operator's ID.
type sessions struct {
	mu     sync.Mutex
	first  push.Screen
	broken error
	opened map[string]push.Opening
}

func (s *sessions) Open(ctx context.Context, o push.Opening, show func(context.Context, push.Screen) (string, error)) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	id, err := show(ctx, s.first)
	if err != nil {
		return err
	}
	if s.broken != nil {
		return s.broken
	}
	s.opened[id] = o
	return nil
}

// world is an app with a live release in production, a short code on the
// simulated operator and a person who agreed.
type world struct {
	*governancetest.World

	t        *testing.T
	ctx      context.Context
	options  push.Options
	svc      *push.Service
	sender   *push.Sender
	operator *operator
	sessions *sessions
	consents *consents
	engine   *approval.Service
	keys     keyring.Keys
	fsys     fstest.MapFS
	logs     *lockedBuffer
	limits   limits.Set
	window   time.Duration
	adapter  string
}

// lockedBuffer collects the log of a sender.
type lockedBuffer struct {
	mu  sync.Mutex
	buf bytes.Buffer
}

func (b *lockedBuffer) Write(p []byte) (int, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.buf.Write(p) //nolint:wrapcheck // a test
}

func (b *lockedBuffer) String() string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.buf.String()
}

func newWorld(t *testing.T) *world {
	t.Helper()
	base := governancetest.New(t)
	w := &world{
		World: base, t: t, ctx: context.Background(), limits: limits.Defaults(), window: 2 * time.Minute, logs: &lockedBuffer{},
		keys: keyring.Keys{DB: base.DB, Crypter: base.Signer}, fsys: project(t),
		consents: &consents{agreed: map[string]bool{}},
		sessions: &sessions{first: push.Screen{Text: "Pay?\n1. Yes\n2. No"}, opened: map[string]push.Opening{}},
	}
	keys, err := runtimes.New(runtimes.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Settings: noSettings{}, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := keys.RotateChannelKey(w.ctx, w.Owner, w.App); err != nil {
		t.Fatal(err)
	}
	if w.engine, err = approval.New(approval.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Now: w.Clock}); err != nil {
		t.Fatal(err)
	}
	w.options = push.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Keys: w.keys, Consents: w.consents, Approvals: w.engine, Documents: documents{w.fsys}, People: people{}, Now: w.Clock,
		Limits:    func(context.Context, pgx.Tx, push.Scope) (limits.Set, error) { return w.limits, nil },
		PINWindow: func(context.Context, push.Scope) (time.Duration, error) { return w.window, nil },
	}
	w.svc = w.service(func(*push.Options) {})
	w.connect()
	w.release()
	w.operator = &operator{Adapter: sim.New(adapter.Config{ID: w.adapter, Now: w.Clock})}
	w.sender = w.newSender(w.DB)
	w.agree(ownNumber, true)
	return w
}

// service returns a service that differs in some options.
func (w *world) service(change func(*push.Options)) *push.Service {
	w.t.Helper()
	o := w.options
	change(&o)
	s, err := push.New(o)
	if err != nil {
		w.t.Fatal(err)
	}
	return s
}

func (w *world) newSender(db *storage.DB) *push.Sender {
	w.t.Helper()
	s, err := push.NewSender(push.SenderOptions{
		DB: db, Keys: w.keys, Consents: w.consents, Adapters: w.operator, Sessions: w.sessions, Now: w.Clock,
		Log: slog.New(slog.NewJSONHandler(w.logs, &slog.HandlerOptions{Level: slog.LevelDebug})),
	})
	if err != nil {
		w.t.Fatal(err)
	}
	return s
}

// connect configures the operator and gives the app the code 847 on it.
func (w *world) connect() {
	w.t.Helper()
	svc, err := connections.New(connections.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, AllowSimulator: true, Now: w.Clock, Limits: w.Limits})
	if err != nil {
		w.t.Fatal(err)
	}
	c, err := svc.Create(w.ctx, w.Owner, "simulator", connections.Settings{Name: "Operator"})
	if err != nil {
		w.t.Fatal(err)
	}
	w.adapter = c.Adapter.ID
	code := w.NewID(w.t)
	w.exec(`INSERT INTO short_codes (id, organization_id, code, country, state, proof, proven_at, adapter_id, created_by)
	        VALUES ($1, $2, '847', 'ET', 'active', 'operator', now(), $3, 'Owner')`, code, w.Org, w.adapter)
	w.exec(`INSERT INTO short_code_routes (id, short_code_id, organization_id, kind, app_id, environment_id) VALUES ($1, $2, $3, 'root', $4, $5)`,
		w.NewID(w.t), code, w.Org, w.App, w.Envs["production"])
}

// release puts the project in production as release 1.
func (w *world) release() {
	w.t.Helper()
	org, app, env := storage.MustUUID(w.Org), storage.MustUUID(w.App), storage.MustUUID(w.Envs["production"])
	release, snapshot := storage.MustUUID(w.NewID(w.t)), storage.MustUUID(w.NewID(w.t))
	err := w.Tx(w.ctx, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		version := func(key string, number byte) (dbgen.PluginVersion, error) {
			return q.InsertPluginVersion(ctx, dbgen.InsertPluginVersionParams{
				ID: storage.MustUUID(w.NewID(w.t)), OrganizationID: org, AppID: app, PluginKey: key, Version: int64(number), BundleSha256: bytes.Repeat([]byte{number}, 32), BundleSize: 1,
				RequiredFeatures: []string{}, Signature: []byte{1}, KeyID: "k", Algorithm: "a", EnvironmentID: env, SourceSnapshotID: snapshot,
				Sources: []pgtype.UUID{snapshot}, PublishedByKind: "user", PublishedByID: "1", PublishedBy: "Owner",
			})
		}
		a, err := version("", 1)
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		p, err := version("notes", 2)
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		if _, err := q.InsertRelease(ctx, dbgen.InsertReleaseParams{
			ID: release, OrganizationID: org, AppID: app, EnvironmentID: env, Sequence: 1, AppVersionID: a.ID, RequiredFeatures: []string{},
			Size: 1, CreatedByKind: "user", CreatedByID: "1", CreatedBy: "Owner",
		}); err != nil {
			return err //nolint:wrapcheck // a test
		}
		_, err = tx.Exec(ctx, `INSERT INTO release_versions (release_id, organization_id, plugin_version_id) VALUES ($1, $2, $3), ($1, $2, $4)`, release, org, a.ID, p.ID)
		return err //nolint:wrapcheck // a test
	})
	if err != nil {
		w.t.Fatal(err)
	}
	w.exec(`UPDATE channels SET release_sequence = 1 WHERE environment_id = $1`, w.Envs["production"])
}

// exec runs a statement that has to change something.
func (w *world) exec(sql string, args ...any) {
	w.t.Helper()
	err := w.Tx(w.ctx, func(ctx context.Context, tx pgx.Tx) error {
		tag, err := tx.Exec(ctx, sql, args...)
		if err == nil && tag.RowsAffected() == 0 {
			return errors.New("a statement of the test changed nothing")
		}
		return err //nolint:wrapcheck // a test
	})
	if err != nil {
		w.t.Fatal(err)
	}
}

// text reads one text, as the organisation of a tenant sees it.
func (w *world) text(tenant storage.Tenant, sql string, args ...any) string {
	w.t.Helper()
	var out string
	if err := w.DB.InTx(w.ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, sql, args...).Scan(&out) //nolint:wrapcheck // a test
	}); err != nil {
		w.t.Fatal(err)
	}
	return out
}

func (w *world) scope() push.Scope {
	return push.Scope{Organization: w.Org, App: w.App, Environment: w.Envs["production"]}
}

func (w *world) person(number string) string {
	w.t.Helper()
	h, err := w.keys.NumberHash(w.ctx, w.Org, w.App, number)
	if err != nil {
		w.t.Fatal(err)
	}
	return h
}

func (w *world) agree(number string, yes bool) {
	w.t.Helper()
	w.consents.set(w.person(number), yes)
}

// acted has the role see that a person did something, at the time of the clock.
func (w *world) acted(number string) {
	w.t.Helper()
	if err := w.svc.Acted(w.ctx, w.scope(), number); err != nil {
		w.t.Fatal(err)
	}
}

// wanted are settings with the given uses on. The quiet hours are the night
// of Addis Ababa, where the clock of the world shows 15:00.
func (w *world) wanted(version int64, confirmation, prompt, pin bool) push.Settings {
	return push.Settings{
		App: w.App, Environment: "production", Confirmation: confirmation, ServerPrompt: prompt, PINInPush: pin, RegisteredName: demoBank,
		QuietHours: push.QuietHours{Start: "21:00", End: "07:00", TimeZone: "Africa/Addis_Ababa"}, Version: version,
	}
}

// approve approves a waiting change.
func (w *world) approve(request string) {
	w.t.Helper()
	if _, err := w.engine.Decide(w.ctx, w.Reviewer, w.App, request, approval.DecisionApprove, "seen"); err != nil {
		w.t.Fatal(err)
	}
}

// put stores settings, with an approval where they need one.
func (w *world) put(in push.Settings) push.Settings {
	w.t.Helper()
	out, err := w.svc.SetSettings(w.ctx, w.Owner, in)
	if err == nil && out.PendingApproval != "" {
		w.approve(out.PendingApproval)
		out, err = w.svc.SetSettings(w.ctx, w.Owner, in)
	}
	if err != nil || out.PendingApproval != "" {
		w.t.Fatalf("store the settings: approval %q, %v", out.PendingApproval, err)
	}
	return out.Settings
}

// allOn switches every use on.
func (w *world) allOn() push.Settings {
	w.t.Helper()
	return w.put(w.wanted(0, true, true, true))
}

// request is a push that may go once the uses are on.
func (w *world) request(key string) push.Request {
	return push.Request{
		Scope: w.scope(), Use: push.UseServerPrompt, To: ownNumber, Plugin: "notes", Page: "home", Params: map[string]string{"amount": amount},
		IdempotencyKey: key, Capabilities: []schema.MessagingCapability{schema.MessagingCapabilityUssdPush},
	}
}

func (w *world) send(r push.Request) string {
	w.t.Helper()
	id, err := w.svc.Send(w.ctx, nil, r)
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

// later moves the clock.
func (w *world) later(d time.Duration) { w.Now = w.Now.Add(d) }

// row is what the database has of a push.
type row struct {
	State, Reason string
	Body          bool
}

func (w *world) row(id string) row {
	w.t.Helper()
	var r row
	if err := w.Tx(w.ctx, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT state, reason, sealed IS NOT NULL FROM ussd_pushes WHERE id = $1`, id).Scan(&r.State, &r.Reason, &r.Body) //nolint:wrapcheck // a test
	}); err != nil {
		w.t.Fatal(err)
	}
	return r
}

func (w *world) wantRow(id string, want row) {
	w.t.Helper()
	if got := w.row(id); got != want {
		w.t.Errorf("the push is %+v, want %+v", got, want)
	}
}

// other is the owner of another organisation.
func (w *world) other() auth.Principal {
	w.t.Helper()
	o, err := w.Tenancy.CreateOrganization(w.ctx, w.Owner.Identity, "globex", "Globex")
	if err != nil {
		w.t.Fatal(err)
	}
	p, err := w.Auth.Resolve(w.ctx, w.Owner.Identity, o.ID)
	if err != nil {
		w.t.Fatal(err)
	}
	return p
}

// stale is the owner without a recent confirmation of presence.
func (w *world) stale() auth.Principal {
	w.t.Helper()
	o := w.Owner
	p, err := w.Auth.Resolve(w.ctx, auth.Identity{Kind: o.Kind, ID: o.ID, UserID: o.UserID, Display: o.Display, SecondFactor: true}, w.Org)
	if err != nil {
		w.t.Fatal(err)
	}
	return p
}

// asRole connects as plux_ussd (DEP-063). The test skips where an
// administrator has not created the role.
func (w *world) asRole() *storage.DB {
	w.t.Helper()
	_, _ = w.DB.Pool().Exec(w.ctx, `GRANT plux_ussd TO CURRENT_USER`)
	member := w.text(storage.Tenant{}, `SELECT coalesce((SELECT pg_has_role(oid, 'MEMBER') FROM pg_roles WHERE rolname = 'plux_ussd'), false)::text`)
	if member != "true" {
		w.t.Skip("the test user cannot act as plux_ussd; see internal/ussd")
	}
	u, err := url.Parse(storagetest.URL())
	if err != nil {
		w.t.Fatal("the test database URL is not a URL")
	}
	q := u.Query()
	q.Set("search_path", w.text(storage.Tenant{}, `SELECT current_schema()::text`))
	q.Set("role", "plux_ussd")
	u.RawQuery = q.Encode()
	db, err := storage.Open(w.ctx, storage.Options{URL: u.String(), MaxConnections: 2})
	if err != nil {
		w.t.Fatal(err)
	}
	w.t.Cleanup(db.Close)
	return db
}

// wantClean fails when a text that others may read holds a number or a
// parameter. It does not show the text.
func wantClean(t *testing.T, what, text string) {
	t.Helper()
	for _, secret := range []string{ownNumber[1:], otherNumber[1:], kenyanNumber[1:], amount} {
		if strings.Contains(text, secret) {
			t.Errorf("%s holds a number or a parameter", what)
		}
	}
}

// wantRefusal checks the code of a refusal and its reason, and that it shows
// nothing.
func wantRefusal(t *testing.T, what string, err error, code plxerr.Code, reason string) {
	t.Helper()
	if err == nil {
		t.Errorf("%s was accepted, want %s", what, code)
		return
	}
	wantClean(t, "the refusal of "+what, err.Error())
	var refusal *plxerr.Error
	if !errors.As(err, &refusal) || refusal.Code != code || refusal.Details["reason"] != reason {
		t.Errorf("%s: %v, want %s with the reason %q", what, err, code, reason)
	}
}
