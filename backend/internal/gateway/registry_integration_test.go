// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package gateway_test

import (
	"context"
	"crypto/rand"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/uuid7"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
)

type ids struct{ g *uuid7.Generator }

func (i ids) New() (string, error) {
	u, err := i.g.New()
	return u.String(), err
}

// world is an organisation with an owner, a viewer and an app, against a
// fresh schema.
type world struct {
	db       *storage.DB
	tenancy  *tenancy.Service
	registry *gateway.Registry
	configs  *gateway.Configs
	cache    *cache.Memory
	log      *audit.Log
	org      string
	owner    auth.Principal
	viewer   auth.Principal
	app      string
	envs     map[string]string
}

func newWorld(t *testing.T) *world {
	t.Helper()
	ctx := context.Background()
	db := storagetest.Open(t)
	backend, err := signing.NewFile(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	gen := ids{g: uuid7.NewGenerator(time.Now, rand.Reader)}
	log := audit.NewLog(gen, nil)
	authService, err := auth.NewService(auth.Options{DB: db, Audit: log, Cache: cache.NewMemory(nil), Crypter: backend, IDs: gen, VerificationURI: "https://p.example/device"})
	if err != nil {
		t.Fatal(err)
	}
	w := &world{db: db, envs: map[string]string{}}
	if w.tenancy, err = tenancy.NewService(tenancy.Options{DB: db, Audit: log, Auth: authService, Crypter: backend, IDs: gen, SigningKeyPrefix: "targets"}); err != nil {
		t.Fatal(err)
	}
	w.cache, w.log = cache.NewMemory(nil), log
	if w.configs, err = gateway.NewConfigs(gateway.ConfigOptions{
		DB: db, Audit: log, Crypter: backend, Cache: w.cache,
		Limits: func(ctx context.Context, tx pgx.Tx, org, app string) (limits.Set, error) {
			return w.tenancy.Effective(ctx, tx, org, app, "")
		},
	}); err != nil {
		t.Fatal(err)
	}
	if w.registry, err = gateway.NewRegistry(gateway.RegistryOptions{DB: db, Audit: log, IDs: gen}); err != nil {
		t.Fatal(err)
	}
	admin, invitation, err := authService.Bootstrap(ctx, "admin@example.com")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := authService.AcceptInvitation(ctx, invitation, "Admin", "correct horse battery"); err != nil {
		t.Fatal(err)
	}
	adminID := auth.Identity{Kind: auth.KindUser, ID: admin.ID, UserID: admin.ID, Display: "Admin", SecondFactor: true, InstallationAdmin: true}.WithStepUp(0)
	o, err := w.tenancy.CreateOrganization(ctx, adminID, "acme", "Acme")
	if err != nil {
		t.Fatal(err)
	}
	w.org = o.ID
	if w.owner, err = authService.Resolve(ctx, adminID, w.org); err != nil {
		t.Fatal(err)
	}
	a, err := w.tenancy.CreateApp(ctx, w.owner, "demo", "Demo")
	if err != nil {
		t.Fatal(err)
	}
	w.app = a.ID
	envs, err := w.tenancy.ListEnvironments(ctx, w.owner, w.app, tenancy.Page{Size: 10})
	if err != nil {
		t.Fatal(err)
	}
	for _, e := range envs {
		w.envs[e.Key] = e.ID
	}
	m, _, err := w.tenancy.AddMember(ctx, w.owner, "", "viewer@example.com", "viewer")
	if err != nil {
		t.Fatal(err)
	}
	if w.viewer, err = authService.Resolve(ctx, auth.Identity{Kind: auth.KindUser, ID: m.UserID, UserID: m.UserID, Display: "v", SecondFactor: true}.WithStepUp(0), w.org); err != nil {
		t.Fatal(err)
	}
	return w
}

func (w *world) upstream(env, name string) gateway.Upstream {
	return gateway.Upstream{
		AppID: w.app, EnvironmentID: w.envs[env], Name: name, BaseURL: "https://api.bank.example/v1",
		Auth: gateway.Auth{Kind: gateway.AuthAPIKey, Header: "X-Api-Key", KeySecret: "bank_key"}, Methods: []string{"GET", "POST"},
		Operations: []gateway.Operation{{
			Name: "pay", Methods: []string{"POST"}, PathPrefix: "/payments", Assurance: "AL2",
			Transaction: &gateway.Transaction{Amount: "/amount", Currency: "/currency", Payee: "/payee"},
		}, {
			Name: "delete", Methods: []string{"POST"}, PathPrefix: "/deletions", Confirmation: &gateway.Confirmation{Content: "/content"},
		}},
	}
}

func code(err error) plxerr.Code {
	c, _ := plxerr.CodeOf(err)
	return c
}

// Verifies: SEC-031, SEC-140.
// An upstream is registered, listed, changed and removed by those who
// manage the app, each change is audited, and a viewer can read but not
// change; the audit never carries a credential.
func TestRegistryLifecycle(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	u, err := w.registry.Create(ctx, w.owner, w.upstream("production", "bank"))
	if err != nil {
		t.Fatalf("Create: %v", err)
	}
	if u.ID == "" || u.Version != 1 || u.Operations[0].Transaction.Payee != "/payee" || u.Assurance != "AL0" {
		t.Errorf("created = %+v", u)
	}
	if _, err := w.registry.Create(ctx, w.owner, w.upstream("production", "bank")); code(err) != plxerr.ResourceExists {
		t.Errorf("the same name twice: %v", err)
	}
	if _, err := w.registry.Create(ctx, w.viewer, w.upstream("production", "other")); code(err) != plxerr.PermissionDenied {
		t.Errorf("a viewer registering: %v", err)
	}
	bad := w.upstream("production", "bad")
	bad.BaseURL = "http://api.bank.example"
	if _, err := w.registry.Create(ctx, w.owner, bad); code(err) != plxerr.InvalidFormat {
		t.Errorf("a cleartext upstream: %v", err)
	}
	if _, err := w.registry.Create(ctx, w.owner, w.upstream("nonexistent", "bank")); err == nil {
		t.Error("an environment of no app")
	}

	got, err := w.registry.Get(ctx, w.viewer, u.ID)
	if err != nil || got.Name != "bank" {
		t.Errorf("a viewer reading: %v %+v", err, got)
	}
	if _, err := w.registry.Create(ctx, w.owner, w.upstream("development", "bank")); err != nil {
		t.Fatalf("the same name in another environment: %v", err)
	}
	all, err := w.registry.List(ctx, w.viewer, w.app, "", storage.Cursor{}, 10)
	if err != nil || len(all) != 2 {
		t.Fatalf("List: %v %d", err, len(all))
	}
	one, err := w.registry.List(ctx, w.viewer, w.app, w.envs["production"], storage.Cursor{}, 10)
	if err != nil || len(one) != 1 {
		t.Fatalf("List of one environment: %v %d", err, len(one))
	}
	next, err := w.registry.List(ctx, w.viewer, w.app, "", storage.Cursor{ID: all[0].EnvironmentID, Key: all[0].Name}, 10)
	if err != nil || len(next) != 1 || next[0].ID != all[1].ID {
		t.Errorf("the page after the first: %v %+v", err, next)
	}

	u.Timeout = 3 * time.Second
	u.Operations = nil
	changed, err := w.registry.Update(ctx, w.owner, u)
	if err != nil || changed.Version != 2 || changed.Timeout != 3*time.Second || len(changed.Operations) != 0 {
		t.Errorf("Update: %v %+v", err, changed)
	}
	moved := u
	moved.EnvironmentID = w.envs["development"]
	if _, err := w.registry.Update(ctx, w.owner, moved); code(err) != plxerr.InvalidFormat {
		t.Errorf("moving to another environment: %v", err)
	}
	if _, err := w.registry.Update(ctx, w.viewer, u); code(err) != plxerr.PermissionDenied {
		t.Errorf("a viewer updating: %v", err)
	}

	resolved, err := w.registry.Resolve(ctx, w.org, w.envs["production"], "bank")
	if err != nil || resolved.ID != u.ID {
		t.Errorf("Resolve: %v %+v", err, resolved)
	}
	if _, err := w.registry.Resolve(ctx, w.org, w.envs["production"], "nope"); code(err) != plxerr.GatewayUpstreamUnknown {
		t.Errorf("an unknown name: %v", err)
	}
	if _, err := w.registry.Resolve(ctx, "00000000-0000-7000-8000-000000000000", w.envs["production"], "bank"); code(err) != plxerr.GatewayUpstreamUnknown {
		t.Errorf("another organisation reading the upstream: %v", err)
	}

	if err := w.registry.Delete(ctx, w.viewer, u.ID); code(err) != plxerr.PermissionDenied {
		t.Errorf("a viewer deleting: %v", err)
	}
	if err := w.registry.Delete(ctx, w.owner, u.ID); err != nil {
		t.Fatalf("Delete: %v", err)
	}
	if _, err := w.registry.Resolve(ctx, w.org, w.envs["production"], "bank"); code(err) != plxerr.GatewayUpstreamUnknown {
		t.Errorf("a deleted upstream still resolves: %v", err)
	}
	var entries int
	err = w.db.InTx(ctx, storage.Tenant{OrganizationID: w.org}, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT count(*) FROM audit_log WHERE action = ANY($1)`,
			[]string{string(audit.UpstreamCreated), string(audit.UpstreamUpdated), string(audit.UpstreamDeleted)}).Scan(&entries)
	})
	if err != nil || entries != 4 {
		t.Errorf("audit entries for the changes = %d, %v (two creations, an update, a deletion)", entries, err)
	}
}

// Verifies: SEC-026.
// An environment has at most one identity provider, which can be read,
// replaced and removed by those who manage the app.
func TestIdentityProviderLifecycle(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	idp := gateway.IdentityProvider{
		AppID: w.app, EnvironmentID: w.envs["production"], Issuer: "https://login.example", JWKSURL: "https://login.example/keys",
		Audiences: []string{"app"}, ForwardClaims: []string{"email"},
	}
	if _, err := w.registry.GetProvider(ctx, w.owner, w.app, idp.EnvironmentID); code(err) != plxerr.ResourceNotFound {
		t.Errorf("none set: %v", err)
	}
	if _, err := w.registry.ProviderFor(ctx, w.org, idp.EnvironmentID); code(err) != plxerr.PreconditionFailed {
		t.Errorf("none set, for a device: %v", err)
	}
	if err := w.registry.SetProvider(ctx, w.viewer, idp); code(err) != plxerr.PermissionDenied {
		t.Errorf("a viewer setting: %v", err)
	}
	if err := w.registry.SetProvider(ctx, w.owner, idp); err != nil {
		t.Fatalf("SetProvider: %v", err)
	}
	idp.Issuer = "https://login2.example"
	if err := w.registry.SetProvider(ctx, w.owner, idp); err != nil {
		t.Fatalf("replace: %v", err)
	}
	got, err := w.registry.ProviderFor(ctx, w.org, idp.EnvironmentID)
	if err != nil || got.Issuer != idp.Issuer || got.ForwardClaims[0] != "email" {
		t.Errorf("ProviderFor: %v %+v", err, got)
	}
	if err := w.registry.DeleteProvider(ctx, w.owner, w.app, idp.EnvironmentID); err != nil {
		t.Fatalf("DeleteProvider: %v", err)
	}
	if _, err := w.registry.ProviderFor(ctx, w.org, idp.EnvironmentID); code(err) != plxerr.PreconditionFailed {
		t.Errorf("after the delete: %v", err)
	}
}

// Verifies: SEC-106, SEC-031.
// The gateway opens the secret an upstream names, in the upstream's
// organisation and no other.
func TestGatewayOpensEnvironmentSecrets(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	if _, err := w.tenancy.SetSecret(ctx, w.owner, w.envs["production"], "bank_key", "s3cret-value"); err != nil {
		t.Fatal(err)
	}
	got, err := w.tenancy.OpenEnvironmentSecret(ctx, w.org, w.envs["production"], "bank_key")
	if err != nil || string(got) != "s3cret-value" {
		t.Fatalf("OpenEnvironmentSecret: %v %q", err, got)
	}
	if _, err := w.tenancy.OpenEnvironmentSecret(ctx, w.org, w.envs["production"], "other"); code(err) != plxerr.ResourceNotFound {
		t.Errorf("a secret that does not exist: %v", err)
	}
	if _, err := w.tenancy.OpenEnvironmentSecret(ctx, "00000000-0000-7000-8000-000000000000", w.envs["production"], "bank_key"); err == nil {
		t.Error("another organisation opened the secret")
	}
	var _ gateway.SecretReader = secretsOf{w.tenancy}
}

// secretsOf adapts the tenancy service the way the server does.
type secretsOf struct{ t *tenancy.Service }

func (s secretsOf) OpenSecret(ctx context.Context, org, env, key string) ([]byte, error) {
	return s.t.OpenEnvironmentSecret(ctx, org, env, key)
}

// Verifies: SEC-103, DAT-090, SEC-026, SEC-031.
// Every change to how the gateway reaches the customer — an upstream, the
// identity provider whose user tokens it believes, a configuration value it
// binds into requests and transactions — needs gateway.manage on the
// environment and a step-up with the security key within five minutes
// (ADR-0108): app.manage, even with secrets.manage, is refused, and so is
// gateway.manage with a step-up that is too old. Reads keep app.read.
func TestGatewayChangesNeedGatewayManageAndAStepUp_SEC_103(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	appOnly := w.owner
	appOnly.Permissions = []auth.Permission{auth.AppRead, auth.AppManage, auth.SecretsManage, auth.EnvironmentManage}
	appOnly.AppPermissions, appOnly.EnvPermissions = nil, nil
	stale := w.owner
	stale.Identity = stale.WithStepUp(auth.StepUpWindow + time.Minute)

	up, err := w.registry.Create(ctx, w.owner, w.upstream("production", "bank"))
	if err != nil {
		t.Fatal(err)
	}
	idp := gateway.IdentityProvider{
		AppID: w.app, EnvironmentID: w.envs["production"], Issuer: "https://login.example", JWKSURL: "https://login.example/keys",
		Audiences: []string{"app"},
	}
	if err := w.registry.SetProvider(ctx, w.owner, idp); err != nil {
		t.Fatal(err)
	}
	payee := w.value("payee", gateway.TierServerBound, gateway.TypeString, "DE89370400440532013000")
	if _, err := w.configs.Set(ctx, w.owner, payee, nil); err != nil {
		t.Fatal(err)
	}
	changes := map[string]func(auth.Principal) error{
		"create an upstream": func(p auth.Principal) error {
			_, err := w.registry.Create(ctx, p, w.upstream("production", "other"))
			return err
		},
		"change an upstream": func(p auth.Principal) error {
			changed := up
			changed.BaseURL = "https://attacker.example/v1"
			_, err := w.registry.Update(ctx, p, changed)
			return err
		},
		"delete an upstream": func(p auth.Principal) error { return w.registry.Delete(ctx, p, up.ID) },
		"set the identity provider": func(p auth.Principal) error {
			other := idp
			other.Issuer, other.JWKSURL = "https://attacker.example", "https://attacker.example/keys"
			return w.registry.SetProvider(ctx, p, other)
		},
		"delete the identity provider": func(p auth.Principal) error {
			return w.registry.DeleteProvider(ctx, p, w.app, w.envs["production"])
		},
		"set a configuration value": func(p auth.Principal) error {
			_, err := w.configs.Set(ctx, p, w.value("payee", gateway.TierServerBound, gateway.TypeString, "GB33BUKB20201555555555"), nil)
			return err
		},
		"delete a configuration value": func(p auth.Principal) error {
			return w.configs.Delete(ctx, p, w.app, w.envs["production"], "payee")
		},
	}
	for name, change := range changes {
		if got := code(change(appOnly)); got != plxerr.PermissionDenied {
			t.Errorf("%s with app.manage and secrets.manage but not gateway.manage: %v, want PermissionDenied", name, got)
		}
		if got := code(change(stale)); got != plxerr.StepUpExpired {
			t.Errorf("%s with a step-up older than five minutes: %v, want StepUpExpired", name, got)
		}
	}
	if got, err := w.registry.Get(ctx, w.owner, up.ID); err != nil || got.BaseURL != up.BaseURL {
		t.Errorf("the upstream changed: %+v, %v", got, err)
	}
	if _, err := w.registry.List(ctx, appOnly, w.app, w.envs["production"], storage.Cursor{}, 10); err != nil {
		t.Errorf("reading the upstreams with app.read was refused: %v", err)
	}
}
