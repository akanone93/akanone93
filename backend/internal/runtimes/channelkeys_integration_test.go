// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes_test

import (
	"bytes"
	"context"
	"sync"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// open unwraps a channel key as the runtime does.
func (h holder) open(t *testing.T, k runtimes.ChannelKey, info []byte) ([]byte, error) {
	t.Helper()
	peer, err := h.public.Agreement.Curve().NewPublicKey(k.Wrapped.EphemeralPublicKey)
	if err != nil {
		t.Fatal(err)
	}
	secret, err := h.keys.Agree(context.Background(), peer)
	if err != nil {
		t.Fatal(err)
	}
	return bundle.UnwrapWithSecret(k.Wrapped, h.public.Agreement, secret, info) //nolint:wrapcheck // a test
}

// mustOpen unwraps a channel key of the world's app.
func (f *fixture) mustOpen(t *testing.T, h holder, runtimeID string, k runtimes.ChannelKey) []byte {
	t.Helper()
	key, err := h.open(t, k, bundle.ChannelKeyInfo(runtimeID, f.App, k.ID))
	if err != nil {
		t.Fatal(err)
	}
	return key
}

// Verifies: USSD-033.
// The first call makes the app's key, every runtime of the app gets the same
// one, and a wrapped key opens for its runtime, app and identifier only.
func TestChannelKeys_USSD_033(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	other, second := f.enrol(t, "mombasa", runtimeproof.BackendVault, f.everyApp())
	mine, err := f.svc.ChannelKeys(f.ctx, f.authenticated(t, h, e.ID), f.App)
	if err != nil {
		t.Fatal(err)
	}
	theirs, err := f.svc.ChannelKeys(f.ctx, f.authenticated(t, other, second.ID), f.App)
	if err != nil {
		t.Fatal(err)
	}
	if len(mine) != 1 || len(theirs) != 1 || mine[0].ID != theirs[0].ID || !mine[0].CreatedAt.Equal(f.Now) {
		t.Fatalf("the runtimes got %d and %d keys", len(mine), len(theirs))
	}
	key := f.mustOpen(t, h, e.ID, mine[0])
	if len(key) != 32 || !bytes.Equal(key, f.mustOpen(t, other, second.ID, theirs[0])) {
		t.Error("two runtimes of the app got different keys")
	}
	for name, open := range map[string]func() ([]byte, error){
		"another runtime's key pair": func() ([]byte, error) {
			return other.open(t, mine[0], bundle.ChannelKeyInfo(e.ID, f.App, mine[0].ID))
		},
		"another runtime": func() ([]byte, error) {
			return h.open(t, mine[0], bundle.ChannelKeyInfo(second.ID, f.App, mine[0].ID))
		},
		"another app": func() ([]byte, error) { return h.open(t, mine[0], bundle.ChannelKeyInfo(e.ID, f.Org, mine[0].ID)) },
		"another key": func() ([]byte, error) { return h.open(t, mine[0], bundle.ChannelKeyInfo(e.ID, f.App, e.ID)) },
		"a content key": func() ([]byte, error) {
			return h.open(t, mine[0], bundle.RuntimeKeyInfo(e.ID, f.App, "production", 1))
		},
	} {
		if _, err := open(); err == nil {
			t.Errorf("the key opens for %s", name)
		}
	}
	if _, err := f.svc.ChannelKeys(f.ctx, runtimes.Runtime{ID: e.ID, Scopes: e.Scopes}, f.App); err == nil {
		t.Error("a runtime that was not authenticated got keys")
	}
}

// Verifies: USSD-033.
// Calls that find no key at the same time make one between them.
func TestChannelKeys_Race_USSD_033(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	rt := f.authenticated(t, h, e.ID)
	const calls = 8
	got, errs := make([][]runtimes.ChannelKey, calls), make([]error, calls)
	var wg sync.WaitGroup
	for i := range calls {
		s := f.svc
		if i%2 == 1 {
			s = f.replica(t)
		}
		wg.Go(func() { got[i], errs[i] = s.ChannelKeys(f.ctx, rt, f.App) })
	}
	wg.Wait()
	for i := range calls {
		if errs[i] != nil || len(got[i]) != 1 || got[i][0].ID != got[0][0].ID {
			t.Fatalf("call %d got %d keys, %v", i, len(got[i]), errs[i])
		}
	}
	if rows := f.Audit(t, audit.ChannelKeysDelivered); len(rows) != 1 {
		t.Errorf("the calls left %d audit entries, want 1", len(rows))
	}
}

// Verifies: USSD-033, SEC-140.
// A delivery is audited in the organisation's chain, once a day for each
// runtime and key.
func TestChannelKeys_Audit_USSD_033(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	other, second := f.enrol(t, "mombasa", runtimeproof.BackendVault)
	deliver := func(h holder, id string) []runtimes.ChannelKey {
		t.Helper()
		keys, err := f.svc.ChannelKeys(f.ctx, f.authenticated(t, h, id), f.App)
		if err != nil {
			t.Fatal(err)
		}
		return keys
	}
	want := func(n int, what string) {
		t.Helper()
		if rows := f.Audit(t, audit.ChannelKeysDelivered); len(rows) != n {
			t.Errorf("%s: %d entries, want %d", what, len(rows), n)
		}
	}
	first := deliver(h, e.ID)
	deliver(h, e.ID)
	want(1, "two calls of a runtime")
	deliver(other, second.ID)
	want(2, "a call of another runtime")
	f.Now = f.Now.Add(24*time.Hour - time.Second)
	deliver(h, e.ID)
	want(2, "a call within a day")
	f.Now = f.Now.Add(time.Second)
	deliver(h, e.ID)
	want(3, "a call after a day")
	rows := f.Audit(t, audit.ChannelKeysDelivered)
	if rows[0].TargetID != first[0].ID || rows[0].Detail != "app "+f.App {
		t.Errorf("the entry = %+v", rows[0])
	}
	var kind, actor, display string
	if err := f.Tx(f.ctx, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT actor_kind, actor_id, actor_display FROM audit_log WHERE action = $1 ORDER BY sequence LIMIT 1`, string(audit.ChannelKeysDelivered)).Scan(&kind, &actor, &display) //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	if kind != "server_runtime" || actor != e.ID || display != "nairobi" {
		t.Errorf("the entry's actor = %s %s %s", kind, actor, display)
	}
}

// Verifies: USSD-033, SEC-140.
// A rotation puts a new key first and keeps the older ones, also when the
// clock of the replica that makes it is behind.
func TestRotateChannelKey_USSD_033(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	rt := f.authenticated(t, h, e.ID)
	before, err := f.svc.ChannelKeys(f.ctx, rt, f.App)
	if err != nil {
		t.Fatal(err)
	}
	now := f.Now
	f.Now = now.Add(-time.Minute)
	id, err := f.svc.RotateChannelKey(f.ctx, f.Owner, f.App)
	f.Now = now
	if err != nil {
		t.Fatal(err)
	}
	after, err := f.svc.ChannelKeys(f.ctx, rt, f.App)
	if err != nil {
		t.Fatal(err)
	}
	if len(after) != 2 || after[0].ID != id || after[1].ID != before[0].ID || !after[0].CreatedAt.After(after[1].CreatedAt) {
		t.Fatalf("after a rotation the runtime gets %+v", after)
	}
	old := f.mustOpen(t, h, e.ID, before[0])
	if !bytes.Equal(old, f.mustOpen(t, h, e.ID, after[1])) || bytes.Equal(old, f.mustOpen(t, h, e.ID, after[0])) {
		t.Error("the rotation changed the old key, or did not draw a new one")
	}
	if rows := f.Audit(t, audit.ChannelKeyRotated); len(rows) != 1 || rows[0].TargetID != id || rows[0].Detail != "app "+f.App {
		t.Errorf("the audit entries = %+v", rows)
	}

	_, err = f.svc.RotateChannelKey(f.ctx, f.Viewer, f.App)
	wantCode(t, err, plxerr.PermissionDenied, "a rotation by a viewer")
	owner, theirs := f.other(t)
	_, err = f.svc.RotateChannelKey(f.ctx, owner, f.App)
	wantCode(t, err, plxerr.ResourceNotFound, "a rotation for another organisation's app")
	_, err = f.svc.RotateChannelKey(f.ctx, f.Owner, theirs)
	wantCode(t, err, plxerr.ResourceNotFound, "a rotation for an app of another organisation")
	_, err = f.svc.RotateChannelKey(f.ctx, f.Owner, "demo")
	wantCode(t, err, plxerr.InvalidFormat, "a rotation for an app by its key")
}

// Verifies: USSD-033, SRV-022, SEC-106.
// The keys of an app are its organisation's: a runtime of another gets none,
// the database shows none, they are stored sealed, and a stored key that is
// moved to another app does not open.
func TestChannelKeys_Isolation_USSD_033(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	owner, theirs := f.other(t)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	other, second := f.enrol(t, "kigali", runtimeproof.BackendVault, runtimes.Scope{OrganizationID: owner.OrganizationID})
	mine, err := f.svc.ChannelKeys(f.ctx, f.authenticated(t, h, e.ID), f.App)
	if err != nil {
		t.Fatal(err)
	}
	stranger := f.authenticated(t, other, second.ID)
	_, err = f.svc.ChannelKeys(f.ctx, stranger, f.App)
	wantRefused(t, err, "the keys of another organisation's app")

	var sealed []byte
	if err := f.Tx(f.ctx, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT sealed FROM text_channel_keys WHERE id = $1`, mine[0].ID).Scan(&sealed) //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	if bytes.Contains(sealed, f.mustOpen(t, h, e.ID, mine[0])) {
		t.Error("the key is stored in the clear")
	}
	for name, tenant := range map[string]storage.Tenant{
		"another organisation": {OrganizationID: owner.OrganizationID}, "the installation": {Scope: storage.ScopeInstallation}, "the ussd scope": {Scope: storage.ScopeUSSD},
	} {
		for _, table := range []string{"text_channel_keys", "text_channel_key_deliveries"} {
			var n int
			if err := f.DB.InTx(f.ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
				return tx.QueryRow(ctx, `SELECT count(*) FROM `+table).Scan(&n) //nolint:wrapcheck // a test
			}); err != nil || n != 0 {
				t.Errorf("%s sees %d rows of %s, %v", name, n, table, err)
			}
		}
	}
	if err := f.DB.InTx(f.ctx, storage.Tenant{OrganizationID: owner.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `INSERT INTO text_channel_keys (id, organization_id, app_id, sealed) VALUES ($1, $2, $3, $4)`, f.NewID(t), owner.OrganizationID, theirs, sealed)
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	if keys, err := f.svc.ChannelKeys(f.ctx, stranger, theirs); err == nil || keys != nil {
		t.Error("a key that was copied to another app opens there")
	}
}
