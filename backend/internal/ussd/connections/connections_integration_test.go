// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package connections_test

import (
	"context"
	"encoding/base64"
	"encoding/hex"
	"fmt"
	"maps"
	"slices"
	"strings"
	"testing"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// secret is a value no row, answer, error or audit entry may hold.
const secret = "canary-4f1c-hmac-secret" //nolint:gosec // a made-up value the test looks for

// password is the same for a message centre, which allows eight characters.
const password = "cnry8Pw!" //nolint:gosec // a made-up value the test looks for

// drafts is a project without plugins, which no test of this package opens.
type drafts struct{}

// DraftFiles returns the empty project.
func (drafts) DraftFiles(context.Context, pgx.Tx, string) (fstest.MapFS, error) {
	return fstest.MapFS{}, nil
}

// fixture is a world with the connections, the short codes and a resolver.
type fixture struct {
	*governancetest.World
	ctx    context.Context
	svc    *connections.Service
	codes  *routing.Service
	res    *routing.Resolver
	engine *approval.Service
}

// newFixture builds the world with an approval engine and the
// data-residency region ET; perOrg tightens the registry when it is not zero.
func newFixture(t *testing.T, perOrg int64) *fixture {
	t.Helper()
	w := governancetest.New(t)
	f := &fixture{World: w, ctx: context.Background()}
	var err error
	if f.engine, err = approval.New(approval.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Now: w.Clock}); err != nil {
		t.Fatal(err)
	}
	f.svc, err = connections.New(connections.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Approvals: f.engine, ResidencyRegion: "ET", AllowSimulator: true, Now: w.Clock,
		Limits: func(ctx context.Context, tx pgx.Tx, org string) (limits.Set, error) {
			set, err := w.Limits(ctx, tx, org)
			if err == nil && perOrg > 0 {
				set, err = set.Tighten(limits.UssdAdaptersPerOrganization, limits.ScopeOrganization, perOrg)
			}
			return set, err //nolint:wrapcheck // a test
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	if f.codes, err = routing.New(routing.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Drafts: drafts{}, Limits: w.Limits, Now: w.Clock}); err != nil {
		t.Fatal(err)
	}
	if f.res, err = routing.NewResolver(w.DB, w.Log, w.Clock); err != nil {
		t.Fatal(err)
	}
	return f
}

// gateway is a connection an operator calls over HTTP.
func gateway(name string) connections.Settings {
	return connections.Settings{
		Name: name, Values: map[string]string{"sessionField": "sid"}, Secrets: map[string]string{"hmacSecret": secret},
		Networks: []string{"196.188.0.0/16"}, Region: "ET",
	}
}

// centre is a connection to a message centre.
func centre(name, host string) connections.Settings {
	return connections.Settings{
		Name: name, Values: map[string]string{"host": host, "port": "2775", "systemId": "plux"},
		Secrets: map[string]string{"password": password}, Region: "ET",
	}
}

// create configures a connection of the world's organisation.
func (f *fixture) create(t *testing.T, profile string, in connections.Settings) connections.Created {
	t.Helper()
	c, err := f.svc.Create(f.ctx, f.Owner, profile, in)
	if err != nil {
		t.Fatal(err)
	}
	return c
}

// register claims a short code in Ethiopia.
func (f *fixture) register(t *testing.T, code string) string {
	t.Helper()
	c, err := f.codes.Register(f.ctx, f.Owner, code, "ET", "")
	if err != nil {
		t.Fatal(err)
	}
	return c.ID
}

// active is a code in service on a connection.
func (f *fixture) active(t *testing.T, code, adapter string) string {
	t.Helper()
	id := f.register(t, code)
	if r, err := f.svc.Switch(f.ctx, f.Owner, id, adapter, ""); err != nil || r.PendingApproval != "" || r.ShortCode.AdapterID != adapter {
		t.Fatalf("the first connection of a code: %+v, %v", r, err)
	}
	if _, err := f.codes.Confirm(f.ctx, f.Owner.Identity, id, "contract 12"); err != nil {
		t.Fatal(err)
	}
	if _, err := f.codes.Decide(f.ctx, f.Owner.Identity, id, true, ""); err != nil {
		t.Fatal(err)
	}
	return id
}

// policy asks for one approver for an action on the security configuration.
func (f *fixture) policy(t *testing.T, action string) {
	t.Helper()
	doc := `{"schemaVersion":"1.0.0","kind":"policy","id":"` + f.NewID(t) + `","key":"ussd-provider","name":"USSD provider","match":{"resources":["securityConfiguration"],"actions":["` + action + `"]},"require":{"approvers":1}}`
	if _, err := f.engine.PutPolicy(f.ctx, f.Owner, "", []byte(doc)); err != nil {
		t.Fatal(err)
	}
}

// approve has the reviewer approve a request and returns its content.
func (f *fixture) approve(t *testing.T, id string) approval.Request {
	t.Helper()
	r, err := f.engine.Decide(f.ctx, f.Reviewer, "", id, approval.DecisionApprove, "fine")
	if err != nil {
		t.Fatal(err)
	}
	return r
}

// list returns the organisation's connections by name.
func (f *fixture) list(t *testing.T, p auth.Principal) map[string]connections.Adapter {
	t.Helper()
	all, err := f.svc.List(f.ctx, p, storage.Cursor{}, 100)
	if err != nil {
		t.Fatal(err)
	}
	out := map[string]connections.Adapter{}
	for _, a := range all {
		out[a.Name] = a
	}
	return out
}

// other creates a second organisation and returns its owner.
func (f *fixture) other(t *testing.T) auth.Principal {
	t.Helper()
	o, err := f.Tenancy.CreateOrganization(f.ctx, f.Owner.Identity, "globex", "Globex")
	if err != nil {
		t.Fatal(err)
	}
	p, err := f.Auth.Resolve(f.ctx, f.Owner.Identity, o.ID)
	if err != nil {
		t.Fatal(err)
	}
	return p
}

// stale is the owner without a recent confirmation of presence.
func (f *fixture) stale(t *testing.T) auth.Principal {
	t.Helper()
	o := f.Owner
	p, err := f.Auth.Resolve(f.ctx, auth.Identity{Kind: o.Kind, ID: o.ID, UserID: o.UserID, Display: o.Display, SecondFactor: true}, f.Org)
	if err != nil {
		t.Fatal(err)
	}
	return p
}

// exec runs a statement for a tenant.
func (f *fixture) exec(tenant storage.Tenant, sql string, args ...any) error {
	return f.DB.InTx(f.ctx, tenant, func(ctx context.Context, tx pgx.Tx) error { //nolint:wrapcheck // a test
		_, err := tx.Exec(ctx, sql, args...)
		return err //nolint:wrapcheck // a test
	})
}

// texts reads a query of one text column for a tenant.
func (f *fixture) texts(t *testing.T, tenant storage.Tenant, sql string, args ...any) (out []string) {
	t.Helper()
	if err := f.DB.InTx(f.ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := tx.Query(ctx, sql, args...)
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		out, err = pgx.CollectRows(rows, pgx.RowTo[string])
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	return out
}

// wantCode checks the code of a refusal.
func wantCode(t *testing.T, err error, want plxerr.Code, what string) {
	t.Helper()
	if code, ok := plxerr.CodeOf(err); !ok || code != want {
		t.Fatalf("%s: %v, want %s", what, err, want)
	}
}

// Verifies: USSD-002, USSD-011.
// A connection is made from a profile, listed without its secrets and removed
// again, by those who may, in their own organisation. The address an operator
// calls ends in 256 bits that are shown once.
func TestConnections_USSD_002(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	profiles, err := f.svc.Profiles(f.Viewer)
	if err != nil || len(profiles) < 5 {
		t.Fatalf("%d profiles, %v", len(profiles), err)
	}
	for _, p := range profiles {
		for _, field := range p.Fields {
			if field.Name == "pathSecret" {
				t.Errorf("the profile %s asks a person for a path secret", p.ID)
			}
		}
	}

	c := f.create(t, "http-generic", gateway("Generic"))
	last := strings.TrimPrefix(c.CallbackPath, "/ussd/v1/gateways/"+c.Adapter.ID+"/")
	if b, err := base64.RawURLEncoding.DecodeString(last); err != nil || len(b) != 32 {
		t.Errorf("the address ends in %d bytes, %v", len(b), err)
	}
	if n := f.create(t, "ethio-telecom-smpp", centre("Centre", "10.1.2.3")); n.CallbackPath != "" {
		t.Error("a message centre has an address to call")
	}
	got := f.list(t, f.Viewer)["Generic"]
	if got.Profile != "http-generic" || !maps.Equal(got.Values, map[string]string{"sessionField": "sid"}) || !slices.Equal(got.SecretsSet, []string{"hmacSecret"}) ||
		len(got.Networks) != 1 || got.Networks[0].String() != "196.188.0.0/16" || !got.Enabled || got.Version != 1 || !got.CreatedAt.Equal(f.Now) || got.Ready {
		t.Errorf("the connection is listed as %+v", got)
	}
	if entries := f.Audit(t, audit.USSDAdapterCreated); len(entries) != 2 || entries[0].TargetID != c.Adapter.ID ||
		entries[0].Detail != "profile http-generic; set sessionField, hmacSecret, allowed networks, region" {
		t.Errorf("the audit log has %+v", entries)
	}

	_, err = f.svc.Create(f.ctx, f.Owner, "http-generic", gateway("generic"))
	wantCode(t, err, plxerr.ResourceExists, "a second connection of a name")
	_, err = f.svc.Create(f.ctx, f.Owner, "no-such-profile", gateway("x"))
	wantCode(t, err, plxerr.InvalidFormat, "an unknown profile")
	_, err = f.svc.Create(f.ctx, f.Viewer, "http-generic", gateway("x"))
	wantCode(t, err, plxerr.PermissionDenied, "a creation by a viewer")
	_, err = f.svc.Create(f.ctx, f.stale(t), "http-generic", gateway("x"))
	wantCode(t, err, plxerr.StepUpRequired, "a creation without a step-up")

	other := f.other(t)
	if n := len(f.list(t, other)); n != 0 {
		t.Errorf("another organisation sees %d connections", n)
	}
	_, err = f.svc.Update(f.ctx, other, c.Adapter.ID, gateway("Taken"), true, 1)
	wantCode(t, err, plxerr.ResourceNotFound, "an update by another organisation")
	wantCode(t, f.svc.Delete(f.ctx, other, c.Adapter.ID), plxerr.ResourceNotFound, "a deletion by another organisation")
	wantCode(t, f.svc.Delete(f.ctx, f.Viewer, c.Adapter.ID), plxerr.PermissionDenied, "a deletion by a viewer")
	if err := f.svc.Delete(f.ctx, f.Owner, c.Adapter.ID); err != nil {
		t.Fatal(err)
	}
	if _, ok := f.list(t, f.Owner)["Generic"]; ok || len(f.Audit(t, audit.USSDAdapterDeleted)) != 1 {
		t.Error("the removed connection is still there, or its removal is not audited")
	}
}

// Verifies: USSD-002, LIM-001.
// An organisation has no more connections than the registry allows.
func TestConnectionLimit_USSD_002(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 1)
	first := f.create(t, "simulator", connections.Settings{Name: "one"})
	_, err := f.svc.Create(f.ctx, f.Owner, "simulator", connections.Settings{Name: "two"})
	wantCode(t, err, plxerr.LimitExceeded, "a connection beyond the limit")
	if err := f.svc.Delete(f.ctx, f.Owner, first.Adapter.ID); err != nil {
		t.Fatal(err)
	}
	f.create(t, "simulator", connections.Settings{Name: "two"})
}

// Verifies: SEC-106, USSD-002.
// No secret is readable in the database, an answer, an error or an audit
// entry; the role that serves the gateways sees not even the sealed ones; and
// a sealed secret opens in its own place only, for Material.
func TestSecretsStaySealed_SEC_106(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	c := f.create(t, "http-generic", gateway("Generic"))
	talking := f.create(t, "africastalking", connections.Settings{
		Name: "Provider", Values: map[string]string{"username": "plux"}, Secrets: map[string]string{"apiKey": secret}, Networks: []string{"196.188.0.0/16"},
	})
	path := func(c connections.Created) string { return c.CallbackPath[strings.LastIndex(c.CallbackPath, "/")+1:] }
	next := gateway("Generic")
	next.Secrets = map[string]string{"hmacSecret": secret + "2", "bearerToken": secret + "3"}
	u, err := f.svc.Update(f.ctx, f.Owner, c.Adapter.ID, next, true, 1)
	if err != nil {
		t.Fatal(err)
	}
	next.Values = map[string]string{"sessionField": "sid", "hmacSecret": secret}
	_, refusal := f.svc.Update(f.ctx, f.Owner, c.Adapter.ID, next, true, 2)
	wantCode(t, refusal, plxerr.InvalidFormat, "a secret among the values")
	said := fmt.Sprintf("%+v %+v %+v %v", c.Adapter, u, f.list(t, f.Owner), refusal)

	tenant := storage.Tenant{OrganizationID: f.Org}
	tables := f.texts(t, tenant, `SELECT relname::text FROM pg_class WHERE relnamespace = current_schema()::regnamespace AND relkind = 'r'`)
	if !slices.Contains(tables, "audit_log") || !slices.Contains(tables, "ussd_adapter_secrets") {
		t.Fatal("the tables are not all there; the check would prove nothing")
	}
	for _, table := range tables {
		said += strings.Join(f.texts(t, tenant, `SELECT t::text FROM `+pgx.Identifier{table}.Sanitize()+` t`), "\n") //nolint:misspell // pgx's own spelling
	}
	for what, v := range map[string]string{"a secret": secret, "the path secret of a gateway": path(c), "the path secret of a provider": path(talking)} {
		if strings.Contains(said, v) || strings.Contains(said, hex.EncodeToString([]byte(v))) {
			t.Errorf("%s is readable", what)
		}
	}

	scope := storage.Tenant{Scope: storage.ScopeUSSD}
	if n := len(f.texts(t, scope, `SELECT id::text FROM ussd_adapters`)); n != 2 {
		t.Errorf("the ussd scope sees %d connections, want 2", n)
	}
	if n := len(f.texts(t, scope, `SELECT name FROM ussd_adapter_secrets`)); n != 0 {
		t.Errorf("the ussd scope sees %d sealed secrets", n)
	}

	m, err := f.svc.Material(f.ctx, c.Adapter.ID)
	if err != nil {
		t.Fatal(err)
	}
	if m.Organization != f.Org || m.Version != 2 || m.Profile.ID != "http-generic" || m.Config.ID != c.Adapter.ID || len(m.Config.Networks) != 1 ||
		m.Config.Values["sessionField"] != "sid" || m.Config.Secrets["hmacSecret"] != secret+"2" || m.Config.Secrets["bearerToken"] != secret+"3" {
		t.Error("the material is not what was filled in last")
	}
	if m, err := f.svc.Material(f.ctx, talking.Adapter.ID); err != nil || m.Config.Secrets["pathSecret"] != path(talking) {
		t.Errorf("the provider's adapter does not get its path secret: %v", err)
	}

	if err := f.exec(tenant, `UPDATE ussd_adapter_secrets a SET ciphertext = b.ciphertext, wrapped_key = b.wrapped_key, key_id = b.key_id
		FROM ussd_adapter_secrets b WHERE a.name = 'bearerToken' AND b.name = 'apiKey'`); err != nil {
		t.Fatal(err)
	}
	if _, err := f.svc.Material(f.ctx, c.Adapter.ID); err == nil {
		t.Error("a secret sealed for another connection opens")
	}
	if _, err := f.svc.Update(f.ctx, f.Owner, talking.Adapter.ID, connections.Settings{Name: "Provider", Networks: []string{"196.188.0.0/16"}}, false, 1); err != nil {
		t.Fatal(err)
	}
	_, err = f.svc.Material(f.ctx, talking.Adapter.ID)
	wantCode(t, err, plxerr.PreconditionFailed, "the material of a disabled connection")
}

// Verifies: USSD-002.
// An update replaces the plain fields, keeps an absent secret, removes an
// empty one, names what changed, and loses against a change it has not seen.
func TestUpdate_USSD_002(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	first := gateway("Generic")
	first.Secrets["bearerToken"] = secret
	id := f.create(t, "http-generic", first).Adapter.ID

	in := gateway("Renamed")
	in.Values = map[string]string{"textField": "body", "msisdnField": ""}
	in.Secrets = map[string]string{"bearerToken": ""}
	u, err := f.svc.Update(f.ctx, f.Owner, id, in, true, 1)
	if err != nil || u.PendingApproval != "" {
		t.Fatalf("the update: %+v, %v", u, err)
	}
	if a := u.Adapter; a.Version != 2 || a.Name != "Renamed" || !maps.Equal(a.Values, map[string]string{"textField": "body"}) || !slices.Equal(a.SecretsSet, []string{"hmacSecret"}) {
		t.Errorf("the updated connection is %+v", a)
	}
	entries := f.Audit(t, audit.USSDAdapterUpdated)
	if len(entries) != 1 || entries[0].Detail != "profile http-generic; changed sessionField, textField, bearerToken, name" {
		t.Errorf("the audit log has %+v", entries)
	}
	_, err = f.svc.Update(f.ctx, f.Owner, id, in, true, 1)
	wantCode(t, err, plxerr.RevisionConflict, "an update of an old version")
	if u, err := f.svc.Update(f.ctx, f.Owner, id, in, true, 2); err != nil || u.Adapter.Version != 2 {
		t.Errorf("an update that changes nothing: version %d, %v", u.Adapter.Version, err)
	}
	in.Secrets = map[string]string{"hmacSecret": ""}
	_, err = f.svc.Update(f.ctx, f.Owner, id, in, true, 2)
	wantCode(t, err, plxerr.GatewayNotAuthenticated, "removing what proves who calls")
	in.Secrets = map[string]string{"pathSecret": "chosen-by-a-person-and-long"} //nolint:gosec // a made-up value the server refuses
	_, err = f.svc.Update(f.ctx, f.Owner, id, in, true, 2)
	wantCode(t, err, plxerr.InvalidFormat, "a path secret from a person")
}

// Verifies: USSD-037.
// A connection whose endpoint is not declared to stand in the installation's
// region carries a warning and still works.
func TestResidencyRegion_USSD_037(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	for region, outside := range map[string]bool{"ET": false, "KE": true, "": true} {
		in := centre("Region-"+region, "10.1.2.3")
		in.Region = region
		if c := f.create(t, "ethio-telecom-smpp", in); c.Adapter.OutsideResidencyRegion != outside {
			t.Errorf("an endpoint in %q: outside = %t", region, c.Adapter.OutsideResidencyRegion)
		}
		if a := f.list(t, f.Owner)[in.Name]; a.OutsideResidencyRegion != outside || a.Region != region {
			t.Errorf("the list says %+v of an endpoint in %q", a, region)
		}
	}
	bad := centre("x", "10.1.2.3")
	bad.Region = "Ethiopia"
	_, err := f.svc.Create(f.ctx, f.Owner, "ethio-telecom-smpp", bad)
	wantCode(t, err, plxerr.InvalidFormat, "a region that is no code")

	undeclared, err := connections.New(connections.Options{DB: f.DB, Audit: f.Log, IDs: f.Gen, Crypter: f.Signer, Limits: f.Limits, Now: f.Clock})
	if err != nil {
		t.Fatal(err)
	}
	all, err := undeclared.List(f.ctx, f.Owner, storage.Cursor{}, 10)
	if err != nil || len(all) != 3 || slices.ContainsFunc(all, func(a connections.Adapter) bool { return a.OutsideResidencyRegion }) {
		t.Errorf("an installation without a region warns: %+v, %v", all, err)
	}
	if _, err := connections.New(connections.Options{DB: f.DB, Audit: f.Log, IDs: f.Gen, Crypter: f.Signer, Limits: f.Limits, ResidencyRegion: "et"}); err == nil {
		t.Error("a region that is no code is taken from the configuration")
	}
}

// Verifies: USSD-010.
// One instance with a working connection is enough, the last problem shows
// when none has one, and the word of an instance that went away expires.
func TestStatus_USSD_010(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	id := f.create(t, "ethio-telecom-smpp", centre("Centre", "10.1.2.3")).Adapter.ID
	scope := storage.Tenant{Scope: storage.ScopeUSSD}
	report := func(organization, instance string, ready bool, problem string) error {
		return f.exec(scope, `INSERT INTO ussd_adapter_status (adapter_id, organization_id, instance, ready, problem, at) VALUES ($1, $2, $3, $4, $5, $6)
			ON CONFLICT (adapter_id, instance) DO UPDATE SET ready = excluded.ready, problem = excluded.problem, at = excluded.at`,
			id, organization, instance, ready, problem, f.Now)
	}
	expect := func(what string, ready bool, problem string) {
		t.Helper()
		if a := f.list(t, f.Owner)["Centre"]; a.Ready != ready || a.Problem != problem {
			t.Errorf("%s: ready %t, problem %q", what, a.Ready, a.Problem)
		}
	}
	if err := report(f.Org, "a", false, "PLX-3202"); err != nil {
		t.Fatal(err)
	}
	expect("a failing instance", false, "PLX-3202")
	if err := report(f.Org, "b", true, ""); err != nil {
		t.Fatal(err)
	}
	expect("a second one that works", true, "")
	f.Now = f.Now.Add(3 * time.Minute)
	expect("both gone", false, "")
	if err := report(f.Org, "a", false, "cannot reach 10.1.2.3"); err == nil {
		t.Error("a problem in words is stored")
	}
	if err := report(f.other(t).OrganizationID, "c", true, ""); err == nil {
		t.Error("a status joins the connection to another organisation")
	}
}

// Verifies: USSD-010, USSD-012.
// A code without a connection gets its first one at once, whatever the
// policies say, and can then be proven by a dial through it. The connection
// cannot be removed while it serves the code.
func TestFirstConnection_USSD_010(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	f.policy(t, connections.ActionSwitchAdapter)
	adapter := f.create(t, "http-generic", gateway("Generic")).Adapter.ID
	code := f.register(t, "847")
	challenge, err := f.codes.StartProof(f.ctx, f.Owner, code)
	if err != nil {
		t.Fatal(err)
	}
	dial := routing.Dial{Adapter: adapter, Code: "847", SubCode: strings.TrimSuffix(challenge.Dial[strings.LastIndex(challenge.Dial, "*")+1:], "#")}
	_, err = f.res.Resolve(f.ctx, dial)
	wantCode(t, err, plxerr.ShortCodeUnavailable, "a dial before the code has a connection")
	if r, err := f.svc.Switch(f.ctx, f.Owner, code, adapter, ""); err != nil || r.PendingApproval != "" || r.ShortCode.AdapterID != adapter {
		t.Fatalf("the first connection: %+v, %v", r, err)
	}
	if got, err := f.res.Resolve(f.ctx, dial); err != nil || got.Kind != routing.KindProof {
		t.Fatalf("the dial that proves the code: %+v, %v", got, err)
	}
	if a := f.list(t, f.Owner)["Generic"]; !slices.Equal(a.ShortCodeIDs, []string{code}) {
		t.Errorf("the connection serves %v", a.ShortCodeIDs)
	}
	wantCode(t, f.svc.Delete(f.ctx, f.Owner, adapter), plxerr.PreconditionFailed, "removing a connection in use")
	if err := f.codes.Release(f.ctx, f.Owner, code); err != nil {
		t.Fatal(err)
	}
	if err := f.svc.Delete(f.ctx, f.Owner, adapter); err != nil {
		t.Errorf("removing a connection no code uses: %v", err)
	}
}

// Verifies: USSD-010.
// Replacing the connection of a code in service takes effect at once where
// no policy guards it, needs a reason, a permission and a step-up, is audited
// and leaves the old connection standing by.
func TestSwitchWithoutPolicy_USSD_010(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	from := f.create(t, "http-generic", gateway("Generic")).Adapter.ID
	to := f.create(t, "ethio-telecom-smpp", centre("Centre", "10.1.2.3")).Adapter.ID
	abroad := gateway("Kenya")
	abroad.Values["country"] = "KE"
	kenya := f.create(t, "http-generic", abroad).Adapter.ID
	off := f.create(t, "ethio-telecom-smpp", centre("Off", "10.1.2.4")).Adapter.ID
	if _, err := f.svc.Update(f.ctx, f.Owner, off, centre("Off", "10.1.2.4"), false, 1); err != nil {
		t.Fatal(err)
	}
	code := f.active(t, "847", from)
	other := f.other(t)
	for name, tc := range map[string]struct {
		by              auth.Principal
		adapter, reason string
		want            plxerr.Code
	}{
		"another organisation":    {other, to, "x", plxerr.ResourceNotFound},
		"a viewer":                {f.Viewer, to, "x", plxerr.PermissionDenied},
		"no step-up":              {f.stale(t), to, "x", plxerr.StepUpRequired},
		"no reason":               {f.Owner, to, " ", plxerr.InvalidFormat},
		"another country":         {f.Owner, kenya, "x", plxerr.PreconditionFailed},
		"a disabled connection":   {f.Owner, off, "x", plxerr.PreconditionFailed},
		"a connection not there":  {f.Owner, f.NewID(t), "x", plxerr.ResourceNotFound},
		"a connection of no form": {f.Owner, "x", "x", plxerr.InvalidFormat},
	} {
		_, err := f.svc.Switch(f.ctx, tc.by, code, tc.adapter, tc.reason)
		wantCode(t, err, tc.want, name)
	}
	r, err := f.svc.Switch(f.ctx, f.Owner, code, to, "the old link fails")
	if err != nil || r.PendingApproval != "" || r.ShortCode.AdapterID != to {
		t.Fatalf("the switch: %+v, %v", r, err)
	}
	if r, err := f.svc.Switch(f.ctx, f.Owner, code, to, ""); err != nil || r.ShortCode.AdapterID != to {
		t.Errorf("a switch to the same connection: %+v, %v", r, err)
	}
	entries := f.Audit(t, audit.USSDAdapterSwitched)
	if len(entries) != 2 || entries[1].TargetID != code || entries[1].Detail != "847 in ET from "+from+" to "+to+": the old link fails" {
		t.Errorf("the audit log has %+v", entries)
	}
	if got := f.texts(t, storage.Tenant{Scope: storage.ScopeUSSD}, `SELECT adapter_id::text FROM short_code_standby WHERE short_code_id = $1`, code); !slices.Equal(got, []string{from}) {
		t.Errorf("%v stands by, want %s", got, from)
	}
	if err := f.svc.Delete(f.ctx, f.Owner, from); err != nil {
		t.Errorf("a standby keeps its connection from being removed: %v", err)
	}
}

// Verifies: USSD-010.
// Where a policy guards it, a switch waits for an approval that shows what
// moves where and why, is spent by that one switch, and does not count for a
// connection that changed after it was given.
func TestSwitchNeedsApproval_USSD_010(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	f.policy(t, connections.ActionSwitchAdapter)
	from := f.create(t, "http-generic", gateway("Generic")).Adapter.ID
	to := f.create(t, "ethio-telecom-smpp", centre("Centre", "10.1.2.3")).Adapter.ID
	code := f.active(t, "847", from)
	const reason = "the contract ends"
	move := func(to string) connections.Switched {
		t.Helper()
		r, err := f.svc.Switch(f.ctx, f.Owner, code, to, reason)
		if err != nil {
			t.Fatal(err)
		}
		return r
	}
	waits := move(to)
	if waits.PendingApproval == "" || waits.ShortCode.AdapterID != from {
		t.Fatalf("a guarded switch: %+v", waits)
	}
	if again := move(to); again.PendingApproval != waits.PendingApproval {
		t.Error("asking again opens a second request")
	}
	req := f.approve(t, waits.PendingApproval)
	for _, want := range []string{`"code":"847"`, `"country":"ET"`, from, to, `"Generic"`, `"Centre"`, reason} {
		if !strings.Contains(string(req.Payload), want) {
			t.Errorf("the approver does not see %s", want)
		}
	}

	if _, err := f.svc.Update(f.ctx, f.Owner, to, centre("Centre", "10.9.9.9"), true, 1); err != nil {
		t.Fatal(err)
	}
	anew := move(to)
	if anew.PendingApproval == "" || anew.PendingApproval == waits.PendingApproval || anew.ShortCode.AdapterID != from {
		t.Fatalf("a switch to a connection that changed after its approval: %+v", anew)
	}
	f.approve(t, anew.PendingApproval)
	if r := move(to); r.PendingApproval != "" || r.ShortCode.AdapterID != to {
		t.Fatalf("the approved switch: %+v", r)
	}
	if back := move(from); back.PendingApproval == "" || back.ShortCode.AdapterID != to {
		t.Fatalf("going back on a spent approval: %+v", back)
	}
}

// Verifies: USSD-010, SEC-106.
// A connection that serves a code in service cannot be pointed elsewhere
// around the approval of a switch: a change of a value, a secret, the
// networks or its being enabled waits, the stored connection stays the old
// one until then, and only the approved change is applied. The request names
// fields and no value. A new name or region needs no approval, and neither
// does a connection without a code in service.
func TestUpdateOfAServingConnectionNeedsApproval_USSD_010(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	f.policy(t, connections.ActionChangeAdapter)
	const before, after = "10.1.2.3", "10.66.66.66"
	id := f.create(t, "ethio-telecom-smpp", centre("Centre", "10.1.2.2")).Adapter.ID
	update := func(version int64, enabled bool, in connections.Settings) connections.Updated {
		t.Helper()
		u, err := f.svc.Update(f.ctx, f.Owner, id, in, enabled, version)
		if err != nil {
			t.Fatal(err)
		}
		return u
	}
	keep := func(name, host string) connections.Settings {
		in := centre(name, host)
		in.Secrets = nil
		return in
	}
	if u := update(1, true, keep("Centre", before)); u.PendingApproval != "" || u.Adapter.Version != 2 {
		t.Fatalf("an update of a connection without a code: %+v", u)
	}
	f.active(t, "847", id)
	stays := func(what string) {
		t.Helper()
		m, err := f.svc.Material(f.ctx, id)
		if err != nil || m.Version != 3 || m.Config.Values["host"] != before || m.Config.Secrets["password"] != password || len(m.Config.Networks) != 0 {
			t.Fatalf("%s: the stored connection changed before the approval (version %d, %v)", what, m.Version, err)
		}
	}
	renamed := keep("Main centre", before)
	renamed.Region = "KE"
	if u := update(2, true, renamed); u.PendingApproval != "" || u.Adapter.Name != "Main centre" || u.Adapter.Version != 3 {
		t.Fatalf("a new name and region: %+v", u)
	}

	moved := keep("Main centre", after)
	moved.Secrets = map[string]string{"password": "nw" + password[2:]}
	waits := update(3, true, moved)
	if waits.PendingApproval == "" || waits.Adapter.Version != 3 || waits.Adapter.Values["host"] != before {
		t.Fatalf("a guarded update: %+v", waits)
	}
	stays("a new host and password")
	networks := keep("Main centre", before)
	networks.Networks = []string{"10.0.0.0/8"}
	for what, u := range map[string]connections.Updated{
		"other networks": update(3, true, networks), "disabling": update(3, false, keep("Main centre", before)),
	} {
		if u.PendingApproval == "" {
			t.Errorf("%s needs no approval", what)
		}
		stays(what)
	}

	// The requests of one connection replace each other, so ask again.
	waits = update(3, true, moved)
	req := f.approve(t, waits.PendingApproval)
	shown := req.Summary + string(req.Payload)
	for _, want := range []string{"host", "password", "847 in ET", "Main centre"} {
		if !strings.Contains(shown, want) {
			t.Errorf("the approver does not see %q in %s", want, shown)
		}
	}
	for _, want := range []string{`"host":"` + before + `"`, `"host":"` + after + `"`} {
		if !strings.Contains(shown, want) {
			t.Errorf("the approver does not see %s in %s", want, shown)
		}
	}
	for _, secret := range []string{password, moved.Secrets["password"]} {
		if strings.Contains(shown, secret) {
			t.Error("the request holds a secret")
		}
	}
	elsewhere := keep("Main centre", after)
	elsewhere.Secrets = map[string]string{"password": "zz" + password[2:]}
	if u := update(3, true, elsewhere); u.PendingApproval == "" || u.PendingApproval == waits.PendingApproval {
		t.Fatal("the approval of one password counts for another")
	}
	stays("another password than the approved one")

	waits = update(3, true, moved)
	f.approve(t, waits.PendingApproval)
	done := update(3, true, moved)
	if done.PendingApproval != "" || done.Adapter.Version != 4 || done.Adapter.Values["host"] != after {
		t.Fatalf("the approved update: %+v", done)
	}
	if m, err := f.svc.Material(f.ctx, id); err != nil || m.Config.Values["host"] != after || m.Config.Secrets["password"] != moved.Secrets["password"] {
		t.Errorf("the approved update is not what is stored: %v", err)
	}
	if entries := f.Audit(t, audit.USSDAdapterUpdated); len(entries) != 3 || entries[2].Detail != "profile ethio-telecom-smpp; changed host, password, region" {
		t.Errorf("the audit log has %+v", entries)
	}
	if u := update(4, true, keep("Main centre", before)); u.PendingApproval == "" {
		t.Error("a spent approval counts again")
	}
}

// Verifies: USSD-011, USSD-012.
// Whoever reaches a simulator can pose as any caller, so an installation
// that does not permit it neither creates, nor uses, nor starts one.
func TestSimulatorNeedsATestInstallation_USSD_012(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	id := f.create(t, "simulator", connections.Settings{Name: "Simulator"}).Adapter.ID
	code := f.register(t, "847")
	strict, err := connections.New(connections.Options{DB: f.DB, Audit: f.Log, IDs: f.Gen, Crypter: f.Signer, Limits: f.Limits, Now: f.Clock})
	if err != nil {
		t.Fatal(err)
	}
	_, err = strict.Create(f.ctx, f.Owner, "simulator", connections.Settings{Name: "Another"})
	wantCode(t, err, plxerr.PreconditionFailed, "a new simulator")
	_, err = strict.Switch(f.ctx, f.Owner, code, id, "")
	wantCode(t, err, plxerr.PreconditionFailed, "a code on the simulator")
	_, err = strict.Material(f.ctx, id)
	wantCode(t, err, plxerr.PreconditionFailed, "an instance of the simulator")
	if _, err := f.svc.Switch(f.ctx, f.Owner, code, id, ""); err != nil {
		t.Errorf("a test installation refuses its simulator: %v", err)
	}
}

// Verifies: USSD-002, USSD-010.
// A profile without a country takes the operator's from its settings.
func TestCountryOfAGenericConnection_USSD_002(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	code := f.register(t, "847")
	in := gateway("Generic")
	in.Values["country"] = "Kenya"
	_, err := f.svc.Create(f.ctx, f.Owner, "http-generic", in)
	wantCode(t, err, plxerr.InvalidFormat, "a country's name")
	in.Values["country"] = "KE"
	_, err = f.svc.Switch(f.ctx, f.Owner, code, f.create(t, "http-generic", in).Adapter.ID, "")
	wantCode(t, err, plxerr.PreconditionFailed, "a connection of another country")
	in.Name, in.Values["country"] = "At home", "ET"
	if _, err := f.svc.Switch(f.ctx, f.Owner, code, f.create(t, "http-generic", in).Adapter.ID, ""); err != nil {
		t.Errorf("a connection of the code's country: %v", err)
	}
}

// Verifies: USSD-010.
// The database itself keeps a code to a connection of its organisation.
func TestTenancyOfConnections_USSD_010(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	theirs, err := f.svc.Create(f.ctx, f.other(t), "http-generic", gateway("Theirs"))
	if err != nil {
		t.Fatal(err)
	}
	code := f.register(t, "847")
	_, err = f.svc.Switch(f.ctx, f.Owner, code, theirs.Adapter.ID, "")
	wantCode(t, err, plxerr.ResourceNotFound, "a connection of another organisation")
	if err := f.exec(storage.Tenant{OrganizationID: f.Org}, `UPDATE short_codes SET adapter_id = $2 WHERE id = $1`, code, theirs.Adapter.ID); err == nil {
		t.Error("the database takes a connection of another organisation")
	}
	if _, err := connections.New(connections.Options{}); err == nil {
		t.Error("a service without its parts is built")
	}
}
