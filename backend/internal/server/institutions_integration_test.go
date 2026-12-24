// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"crypto/x509"
	"encoding/json"
	"encoding/pem"
	"path/filepath"
	"strings"
	"testing"
	"testing/fstest"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/dsr"
	"github.com/nightCode42/plux3/backend/internal/function"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/userdata/keyring"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// functionDraft is an app with the one function "store".
type functionDraft struct{}

func (functionDraft) DraftFiles(context.Context, pgx.Tx, string) (fstest.MapFS, error) {
	return fstest.MapFS{"functions/store/function.json": {Data: []byte(`{"name":"store","placement":"server"}`)}}, nil
}

// functionBank answers as a storage delegate that is a Plux Function.
type functionBank struct {
	t    *testing.T
	bank *delegatetest.Server
	want function.ServerCall
	// fail is how it fails instead of answering, if it does.
	fail func(*function.Result) error
}

func (f *functionBank) InvokeServer(_ context.Context, c function.ServerCall) (function.Result, error) {
	var out function.Result
	if f.fail != nil {
		err := f.fail(&out)
		return out, err
	}
	reply, err := f.bank.Answer(c.Input)
	if err != nil {
		return out, err //nolint:wrapcheck // a test
	}
	c.Input = nil
	if c.OrganizationID != f.want.OrganizationID || c.AppID != f.want.AppID || c.EnvironmentID != f.want.EnvironmentID || c.Function != f.want.Function || c.Alias != "" {
		f.t.Error("the call names another function, app or environment")
	}
	out.Output, err = json.Marshal(reply)
	return out, err //nolint:wrapcheck // a test
}

// A request about an end user reaches the storage delegate of every
// environment of the app as the registry has it: an endpoint over mutual TLS
// and a Plux Function. A delegate that does not answer fails the request and
// keeps no other from erasing, what a function says of the failure is not
// passed on, and one that is switched off is not asked.
//
// Verifies: CHN-017, SEC-162.
func TestDataSubjectsReachInstitutions_CHN_017(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := governancetest.New(t)
	cfg := testConfig(t, base+"signing:\n  directory: \""+filepath.Join(t.TempDir(), "keys")+"\"\n")
	backend, err := BuildSigning(cfg)
	if err != nil {
		t.Fatal(err)
	}
	built, err := BuildServices(ctx, cfg, w.DB, cache.NewMemory(nil), limits.Defaults(), backend, WorkDeps{Log: discard()})
	if err != nil {
		t.Fatal(err)
	}
	// The app has been used over a text channel, so its people have names.
	if _, err := built.Runtimes.RotateChannelKey(ctx, w.Owner, w.App); err != nil {
		t.Fatal(err)
	}
	engine, err := approval.New(approval.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	identities, err := registry.New(registry.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: backend, Approvals: engine, Drafts: functionDraft{}, ResidencyRegion: "ET", Now: w.Clock,
		Policy: httpx.Policy{AllowLoopback: true},
		Limits: func(ctx context.Context, tx pgx.Tx, org, _ string) (limits.Set, error) { return w.Limits(ctx, tx, org) },
	})
	if err != nil {
		t.Fatal(err)
	}
	endpoint, behind := storageBank(t), storageBank(t)
	pair := endpoint.ClientCertificate()
	key, err := x509.MarshalPKCS8PrivateKey(pair.PrivateKey)
	if err != nil {
		t.Fatal(err)
	}
	put := func(environment string, in registry.DelegateSettings, version int64) registry.Delegate {
		t.Helper()
		d, err := identities.PutDelegate(ctx, w.Owner, registry.AppTarget{App: w.App, Environment: environment}, registry.PurposeStorage, in, version)
		if err != nil {
			t.Fatal(err)
		}
		return d
	}
	put("production", registry.DelegateSettings{
		Transport: registry.TransportHTTPS, Endpoint: endpoint.Endpoint(), ServerRoots: string(endpoint.RootPEM()), Region: "ET", Enabled: true,
		ClientCertificate: string(pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: pair.Certificate[0]})),
		ClientKey:         string(pem.EncodeToMemory(&pem.Block{Type: "PRIVATE KEY", Bytes: key})),
	}, 0)
	viaFunction := registry.DelegateSettings{Transport: registry.TransportFunction, Function: "store", Enabled: true}
	staging := put("staging", viaFunction, 0)

	functions := &functionBank{t: t, bank: behind, want: function.ServerCall{
		OrganizationID: w.Org, AppID: w.App, EnvironmentID: w.Envs["staging"], Function: "store",
	}}
	service := func(functions function.ServerInvoker) (*dsr.Service, *userdata.Delegated) {
		t.Helper()
		institutions, err := userdata.NewDelegated(userdata.DelegatedOptions{
			Delegates: storageDelegates(identities, functions),
			Limits:    func(context.Context, string, string) (limits.Set, error) { return limits.Defaults(), nil },
		})
		if err != nil {
			t.Fatal(err)
		}
		s, err := dsr.NewService(dsr.Options{
			DB: w.DB, Audit: w.Log, IDs: w.Gen, Limits: w.Limits, Institutions: institutions,
			NumberHash: func(context.Context, *dbgen.Queries, string, string, string) ([]byte, error) { return nil, nil },
			PersonHash: func(context.Context, *dbgen.Queries, string, string, string) ([]byte, error) { return nil, nil },
			UserData: userdata.NewSubjects(func(ctx context.Context, q *dbgen.Queries, _, app string) ([]userdata.Key, error) {
				return keyring.Keys(ctx, q, backend, app)
			}),
		})
		if err != nil {
			t.Fatal(err)
		}
		return s, institutions
	}
	subjects, institutions := service(functions)
	person := dsr.Subject{Kind: dsr.KindEndUser, ID: "cust-1", AppID: w.App}
	keep := func(environments ...string) {
		t.Helper()
		for _, environment := range environments {
			store, err := institutions.For(userdata.Scope{Organization: w.Org, App: w.App, Environment: w.Envs[environment], User: person.ID})
			if err != nil {
				t.Fatal(err)
			}
			if _, err := store.Put(ctx, "wallet/notes", textrt.Record{Key: environment, Value: json.RawMessage(`"kept in ` + environment + `"`)}); err != nil {
				t.Fatal(err)
			}
		}
	}

	keep("production", "staging")
	archive, err := subjects.Export(ctx, w.Owner, person)
	if err != nil {
		t.Fatal(err)
	}
	for _, environment := range []string{"production", "staging"} {
		if !strings.Contains(string(archive.JSON), "kept in "+environment) {
			t.Errorf("the export has nothing of %s", environment)
		}
	}
	erased, err := subjects.Erase(ctx, w.Owner, person)
	if err != nil || len(erased.Erased) != 1 || erased.Erased[0].Store != dsr.StorageDelegates || erased.Erased[0].Rows != 2 {
		t.Errorf("erased %v, %v; want the two records of the institution", erased.Erased, err)
	}

	for name, fail := range map[string]func(*function.Result) error{
		"an error of the platform": func(*function.Result) error {
			return plxerr.New(plxerr.FunctionNotFound, "no function for cust-1")
		},
		"an error of its own": func(r *function.Result) error {
			r.Business = &function.BusinessError{Code: "GONE", MessageKey: "cust-1"}
			return nil
		},
	} {
		keep("production", "staging")
		functions.fail = fail
		_, err := subjects.Erase(ctx, w.Owner, person)
		if code, _ := plxerr.CodeOf(err); code != plxerr.UserDataDelegateFailed || strings.Contains(err.Error(), "cust-1") {
			t.Errorf("%s: %s, want PLX-5600 without the person", name, code)
		}
		if archive, err := subjects.Export(ctx, w.Owner, person); err == nil {
			t.Errorf("%s: an export of %d rows without the function's", name, archive.Rows)
		}
		functions.fail = nil
		if n, err := institutions.Erase(ctx, w.Org, w.App, person.ID); err != nil || n != 1 {
			t.Errorf("%s: %d records were left, %v; want only the function's", name, n, err)
		}
	}

	viaFunction.Enabled = false
	put("staging", viaFunction, staging.Version)
	if n, err := institutions.Erase(ctx, w.Org, w.App, person.ID); err != nil || n != 0 {
		t.Errorf("with the function switched off: %d, %v", n, err)
	}

	// What the server builds asks the registry too. This process has no
	// runner, so the function cannot answer.
	other, err := w.Tenancy.CreateApp(ctx, w.Owner, "second", "Second")
	if err != nil {
		t.Fatal(err)
	}
	viaFunction.Enabled = true
	if _, err := identities.PutDelegate(ctx, w.Owner, registry.AppTarget{App: other.ID, Environment: "production"}, registry.PurposeStorage, viaFunction, 0); err != nil {
		t.Fatal(err)
	}
	if _, err := built.Runtimes.RotateChannelKey(ctx, w.Owner, other.ID); err != nil {
		t.Fatal(err)
	}
	_, err = built.DataSubjects.Erase(ctx, w.Owner, dsr.Subject{Kind: dsr.KindEndUser, ID: "cust-1", AppID: other.ID})
	if code, _ := plxerr.CodeOf(err); code != plxerr.UserDataDelegateFailed {
		t.Errorf("the service the server builds: %v, want PLX-5600", err)
	}
}

func storageBank(t *testing.T) *delegatetest.Server {
	t.Helper()
	bank, err := delegatetest.New(delegatetest.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(bank.Close)
	return bank
}
