// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimesync_test

import (
	"context"
	"crypto/x509"
	"encoding/pem"
	"errors"
	"fmt"
	"slices"
	"strings"
	"testing"

	"connectrpc.com/connect"
	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
	ussdrelease "github.com/nightCode42/plux3/backend/internal/ussd/release"
)

const (
	authKind    = runtimepb.ConnectionKind_CONNECTION_KIND_AUTH_DELEGATE
	storageKind = runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE
)

// delegate puts the delegate of the app in production into service. bank names
// its endpoint and its certificates.
func (w *world) delegate(t *testing.T, bank *delegatetest.Server, purpose registry.Purpose) (registry.Delegate, registry.DelegateSettings) {
	t.Helper()
	ctx, app := t.Context(), registry.AppTarget{App: w.App, Environment: "production"}
	pair := bank.ClientCertificate()
	key, err := x509.MarshalPKCS8PrivateKey(pair.PrivateKey)
	if err != nil {
		t.Fatal(err)
	}
	in := registry.DelegateSettings{
		Transport: registry.TransportHTTPS, Endpoint: bank.Endpoint(), ServerRoots: string(bank.RootPEM()), Region: "ET",
		ClientCertificate: string(pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: pair.Certificate[0]})),
		ClientKey:         string(pem.EncodeToMemory(&pem.Block{Type: "PRIVATE KEY", Bytes: key})),
	}
	d, err := w.identities.PutDelegate(ctx, w.Owner, app, purpose, in, 0)
	if err != nil {
		t.Fatal(err)
	}
	if purpose == registry.PurposeAuth {
		if d, err = w.identities.AddKey(ctx, w.Owner, app, registry.NewKey{Use: registry.UsePIN, KeyID: delegatetest.PINKeyID, PublicKey: bank.PINKey().Bytes()}); err != nil {
			t.Fatal(err)
		}
	}
	in.Enabled = true
	if d, err = w.identities.PutDelegate(ctx, w.Owner, app, purpose, in, d.Version); err != nil {
		t.Fatal(err)
	}
	return d, in
}

// opener returns what opens connections as a deployment does.
func (w *world) opener(t *testing.T, d *deployment) *ussdrelease.ChannelKeys {
	t.Helper()
	client, err := ussdrelease.NewClient(ussdrelease.ClientOptions{HTTP: d.http, BaseURL: w.url, RuntimeID: d.id, Prover: d, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	keys, err := ussdrelease.NewChannelKeys(client, signing.RuntimeOnly(d.keys))
	if err != nil {
		t.Fatal(err)
	}
	return keys
}

// A runtime that serves an app opens the key with which Plux signs in at the
// app's auth and storage delegates. A runtime of another app is refused, and so
// is one whose keys are not where the delegate's environment wants them. A
// delegate is only what it is registered as, and gives nothing out when it is
// switched off. Every delivery is audited, without the secret.
//
// Verifies: USSD-020, USSD-032, USSD-033, CHN-017.
func TestServesDelegateSecrets_USSD_020(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newWorld(t)
	bank, err := delegatetest.New(delegatetest.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(bank.Close)
	auth, settings := w.delegate(t, bank, registry.PurposeAuth)
	storage, _ := w.delegate(t, bank, registry.PurposeStorage)
	second, err := w.Tenancy.CreateApp(ctx, w.Owner, "second", "Second")
	if err != nil {
		t.Fatal(err)
	}
	keys := w.opener(t, w.enrol(t, "one"))
	for kind, d := range map[runtimepb.ConnectionKind]registry.Delegate{authKind: auth, storageKind: storage} {
		got, version, err := keys.ConnectionSecrets(ctx, kind, d.ID)
		if err != nil || version != d.Version || len(got) != 1 || got[registry.SecretClientKey] != settings.ClientKey {
			t.Errorf("%s: version %d with %d secrets, %v", kind, version, len(got), err)
		}
	}
	for name, id := range map[string]string{"a storage delegate as an auth delegate": storage.ID, "no delegate": noConnection} {
		if _, _, err := keys.ConnectionSecrets(ctx, authKind, id); connect.CodeOf(err) != connect.CodeNotFound {
			t.Errorf("%s: %v, want not found", name, err)
		}
	}
	stranger := w.opener(t, w.enrol(t, "two", runtimes.Scope{OrganizationID: w.Org, AppID: second.ID}))
	if _, _, err := stranger.ConnectionSecrets(ctx, authKind, auth.ID); !errors.Is(err, ussdrelease.ErrRefused) {
		t.Errorf("a runtime of another app: %v, want PLX-6309", err)
	}

	settings.Enabled, settings.ClientKey = false, ""
	if _, err := w.identities.PutDelegate(ctx, w.Owner, registry.AppTarget{App: w.App, Environment: "production"}, registry.PurposeStorage, settings, storage.Version); err != nil {
		t.Fatal(err)
	}
	if got, _, err := keys.ConnectionSecrets(ctx, storageKind, storage.ID); err == nil || len(got) != 0 {
		t.Error("a delegate that is switched off gives its secrets out")
	}
	// Only production, where the delegate is, now asks for keys in hardware.
	if _, err := w.configs.Set(ctx, w.Owner, seccfg.Change{AppID: w.App, EnvironmentID: w.Envs["production"], Profile: "standard", Overrides: []byte(`{"runtimeKeyBackend":"pkcs11"}`)}); err != nil {
		t.Fatal(err)
	}
	if _, _, err := keys.ConnectionSecrets(ctx, authKind, auth.ID); !errors.Is(err, ussdrelease.ErrRefused) {
		t.Errorf("a runtime with its keys in a file: %v, want PLX-6309", err)
	}

	var delivered []string
	if err := w.Tx(ctx, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := tx.Query(ctx, `SELECT target_kind || ' ' || target_id || ' ' || detail FROM audit_log WHERE action = $1`, string(audit.ConnectionSecretsDelivered))
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		delivered, err = pgx.CollectRows(rows, pgx.RowTo[string])
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	slices.Sort(delivered)
	want := []string{fmt.Sprintf("auth_delegate %s version %d", auth.ID, auth.Version), fmt.Sprintf("storage_delegate %s version %d", storage.ID, storage.Version)}
	if !slices.Equal(delivered, want) || strings.Contains(strings.Join(delivered, ""), "PRIVATE KEY") {
		t.Errorf("the audit log has %d deliveries, want %q", len(delivered), want)
	}
}
