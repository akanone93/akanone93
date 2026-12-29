// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes_test

import (
	"bytes"
	"context"
	"crypto/aes"
	"crypto/cipher"
	"encoding/json"
	"errors"
	"reflect"
	"slices"
	"strings"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// environmentKeys lists the environments of the world's app a runtime gets.
func environmentKeys(t *testing.T, list []runtimes.Environment) []string {
	t.Helper()
	var out []string
	for _, e := range list {
		out = append(out, e.AppID+"/"+e.Key)
	}
	slices.Sort(out)
	return out
}

// Verifies: USSD-032.
// A runtime gets the environments of its scopes, each once. An app with one
// environment that refuses its keys is left out whole, and only that app.
func TestEnvironments_USSD_032(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	owner, theirs := f.other(t)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault, f.everyApp(), runtimes.Scope{OrganizationID: owner.OrganizationID, AppID: theirs})
	rt := f.authenticated(t, h, e.ID)
	all, err := f.svc.Environments(f.ctx, rt)
	if err != nil {
		t.Fatal(err)
	}
	var mine, others int
	for _, env := range all {
		switch {
		case env.OrganizationID == f.Org && env.AppID == f.App:
			mine++
			if env.ID != f.Envs[env.Key] || env.Production != (env.Key == "production") {
				t.Errorf("the environment = %+v", env)
			}
		case env.OrganizationID == owner.OrganizationID && env.AppID == theirs:
			others++
		default:
			t.Errorf("an environment outside the scopes: %+v", env)
		}
	}
	if mine != len(f.Envs) || others == 0 {
		t.Fatalf("the runtime gets %d and %d environments", mine, others)
	}
	doubled := rt
	doubled.Scopes = append(slices.Clone(rt.Scopes), f.app())
	if again, err := f.svc.Environments(f.ctx, doubled); err != nil || !reflect.DeepEqual(environmentKeys(t, again), environmentKeys(t, all)) {
		t.Errorf("overlapping scopes give %v, %v", environmentKeys(t, again), err)
	}

	f.profile(t, "production", "maximum")
	after, err := f.svc.Environments(f.ctx, rt)
	if err != nil {
		t.Fatal(err)
	}
	if len(after) != others || slices.ContainsFunc(after, func(env runtimes.Environment) bool { return env.AppID == f.App }) {
		t.Errorf("after the setting was tightened the runtime gets %v", environmentKeys(t, after))
	}
}

// openConnection opens the sealed secrets of a connection as the runtime does.
func (h holder) openConnection(t *testing.T, sealed runtimes.SealedConnection, runtimeID, connectionID string) map[string]string {
	t.Helper()
	key, err := h.open(t, runtimes.ChannelKey{Wrapped: sealed.Key}, bundle.ConnectionKeyInfo(runtimeID, connectionID))
	if err != nil {
		t.Fatal(err)
	}
	block, err := aes.NewCipher(key)
	if err != nil {
		t.Fatal(err)
	}
	aead, err := cipher.NewGCM(block)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := aead.Open(nil, sealed.Nonce, sealed.Ciphertext, bundle.ConnectionData(connectionID, sealed.Version+1)); err == nil {
		t.Error("the secrets open as those of another version")
	}
	plain, err := aead.Open(nil, sealed.Nonce, sealed.Ciphertext, bundle.ConnectionData(connectionID, sealed.Version))
	if err != nil {
		t.Fatal(err)
	}
	var out map[string]string
	if err := json.Unmarshal(plain, &out); err != nil {
		t.Fatal(err)
	}
	return out
}

// Verifies: USSD-033, SEC-140.
// The secrets of a connection open for the runtime that asked only, and every
// delivery is audited without them. A connection outside the runtime's
// scopes, or in an app whose environments refuse its keys, is not delivered.
func TestSealConnection_USSD_033(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	owner, theirs := f.other(t)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	rt := f.authenticated(t, h, e.ID)
	connection := runtimes.Connection{
		Kind: "ussd_adapter", ID: f.NewID(t), OrganizationID: f.Org, AppID: f.App, Version: 3,
		Secrets: map[string]string{"password": "correct-horse"},
	}
	sealed, err := f.svc.SealConnection(f.ctx, rt, connection)
	if err != nil {
		t.Fatal(err)
	}
	if sealed.Version != 3 || bytes.Contains(sealed.Ciphertext, []byte("correct-horse")) {
		t.Fatal("the secrets are not sealed for their version")
	}
	if got := h.openConnection(t, sealed, e.ID, connection.ID); !reflect.DeepEqual(got, connection.Secrets) {
		t.Error("the runtime opens other secrets than the connection's")
	}
	rows := f.Audit(t, audit.ConnectionSecretsDelivered)
	if len(rows) != 1 || rows[0].TargetID != connection.ID || rows[0].Detail != "version 3" || strings.Contains(rows[0].Detail, "correct") {
		t.Errorf("the audit entries = %+v", rows)
	}

	wide := connection
	wide.AppID, wide.Secrets = "", nil
	sealed, err = f.svc.SealConnection(f.ctx, rt, wide)
	if err != nil {
		t.Fatal(err)
	}
	if got := h.openConnection(t, sealed, e.ID, wide.ID); got == nil || len(got) != 0 {
		t.Errorf("a connection without secrets opens to %v", got)
	}

	for name, change := range map[string]func(*runtimes.Connection){
		"another organisation":      func(c *runtimes.Connection) { c.OrganizationID, c.AppID = owner.OrganizationID, theirs },
		"its organisation-wide one": func(c *runtimes.Connection) { c.OrganizationID, c.AppID = owner.OrganizationID, "" },
		"another app":               func(c *runtimes.Connection) { c.AppID = theirs },
	} {
		c := connection
		change(&c)
		out, err := f.svc.SealConnection(f.ctx, rt, c)
		wantRefused(t, err, name)
		if out.Ciphertext != nil {
			t.Errorf("%s: secrets were returned", name)
		}
	}
	if _, err := f.svc.SealConnection(f.ctx, runtimes.Runtime{ID: e.ID, Scopes: rt.Scopes}, connection); err == nil {
		t.Error("a runtime that was not authenticated got secrets")
	}
	f.profile(t, "development", "maximum")
	_, err = f.svc.SealConnection(f.ctx, rt, connection)
	wantRefused(t, err, "a connection after the setting was tightened")
	if n := len(f.Audit(t, audit.ConnectionSecretsDelivered)); n != 2 {
		t.Errorf("%d deliveries were audited, want 2", n)
	}
}

// Verifies: USSD-033.
// The api role opens every key of an app, the first one first, and clears each
// after its use. A failing use stops the walk; a key that does not open is an
// error.
func TestOpenChannelKeys_USSD_033(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	rt := f.authenticated(t, h, e.ID)
	open := func(app string, use func(string, []byte) error) error {
		return f.DB.InTx(f.ctx, storage.Tenant{OrganizationID: f.Org}, func(ctx context.Context, tx pgx.Tx) error {
			return runtimes.OpenChannelKeys(ctx, dbgen.New(tx), f.Signer, app, use)
		})
	}
	if err := open(f.App, func(string, []byte) error { return errors.New("there is no key") }); err != nil {
		t.Fatalf("an app without keys: %v", err)
	}
	if _, err := f.svc.ChannelKeys(f.ctx, rt, f.App); err != nil {
		t.Fatal(err)
	}
	f.Now = f.Now.Add(1)
	if _, err := f.svc.RotateChannelKey(f.ctx, f.Owner, f.App); err != nil {
		t.Fatal(err)
	}
	delivered, err := f.svc.ChannelKeys(f.ctx, rt, f.App)
	if err != nil {
		t.Fatal(err)
	}
	var ids []string
	var kept [][]byte
	var seen [][]byte
	if err := open(f.App, func(id string, key []byte) error {
		ids, kept, seen = append(ids, id), append(kept, key), append(seen, bytes.Clone(key))
		return nil
	}); err != nil {
		t.Fatal(err)
	}
	if len(ids) != 2 || ids[0] != delivered[1].ID || ids[1] != delivered[0].ID {
		t.Fatalf("the keys were opened as %v", ids)
	}
	for i, k := range seen {
		if !bytes.Equal(k, f.mustOpen(t, h, e.ID, delivered[1-i])) {
			t.Error("the api role opens another key than the runtime gets")
		}
		if !bytes.Equal(kept[i], make([]byte, len(k))) {
			t.Error("a key was not cleared after its use")
		}
	}

	stop, calls := errors.New("stop"), 0
	if err := open(f.App, func(string, []byte) error { calls++; return stop }); !errors.Is(err, stop) || calls != 1 {
		t.Errorf("a failing use: %v after %d calls", err, calls)
	}
	if err := open("demo", nil); err == nil {
		t.Error("an app named by its key was accepted")
	}
	if err := f.Tx(f.ctx, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `UPDATE text_channel_keys SET sealed = '\x00' WHERE id = $1`, ids[0])
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	if err := open(f.App, func(string, []byte) error { t.Error("a key was used"); return nil }); err == nil {
		t.Error("a damaged key opened")
	}
}

// Verifies: USSD-031.
// An administrator's call is refused for an identifier that is none or names
// nothing, for a revoked runtime, for an unusable reason or scope, and for
// keys that were enrolled before. Nothing changes.
func TestAdministratorRefusals_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	unknown := f.NewID(t)
	request := func() string { return newHolder(t, f.Now, workload).request(t, runtimeproof.BackendVault, f.Now) }
	calls := map[string]func(id string) error{
		"get": func(id string) error { _, err := f.svc.Get(f.ctx, f.Owner, id); return err },
		"scopes": func(id string) error {
			_, err := f.svc.SetScopes(f.ctx, f.Owner, id, []runtimes.Scope{f.app()})
			return err
		},
		"rotate": func(id string) error { _, err := f.svc.Rotate(f.ctx, f.Owner, id, request()); return err },
		"revoke": func(id string) error { _, err := f.svc.Revoke(f.ctx, f.Owner, id, "lost"); return err },
	}
	for name, call := range calls {
		wantCode(t, call("nairobi"), plxerr.InvalidFormat, name+" by name")
		wantCode(t, call(unknown), plxerr.ResourceNotFound, name+" of no runtime")
	}

	for name, call := range map[string]func() error{
		"list": func() error { _, err := f.svc.List(f.ctx, f.Viewer, storage.Cursor{}, 10); return err },
		"get":  func() error { _, err := f.svc.Get(f.ctx, f.Viewer, e.ID); return err },
		"scopes": func() error {
			_, err := f.svc.SetScopes(f.ctx, f.Viewer, e.ID, []runtimes.Scope{f.everyApp()})
			return err
		},
		"rotate": func() error { _, err := f.svc.Rotate(f.ctx, f.Viewer, e.ID, request()); return err },
		"revoke": func() error { _, err := f.svc.Revoke(f.ctx, f.Viewer, e.ID, "lost"); return err },
	} {
		wantCode(t, call(), plxerr.PermissionDenied, name+" by a viewer")
	}

	_, err := f.svc.Revoke(f.ctx, f.Owner, e.ID, "")
	wantCode(t, err, plxerr.InvalidFormat, "a revocation without a reason")
	_, err = f.svc.Revoke(f.ctx, f.Owner, e.ID, "\xff")
	wantCode(t, err, plxerr.InvalidFormat, "a reason that is no text")
	_, err = f.svc.Revoke(f.ctx, f.Owner, e.ID, strings.Repeat("x", 4000))
	wantCode(t, err, plxerr.LimitExceeded, "a reason that is too long")
	for name, c := range map[string]struct {
		scopes []runtimes.Scope
		want   plxerr.Code
	}{
		"none":                  {nil, plxerr.InvalidStructure},
		"an organisation's key": {[]runtimes.Scope{{OrganizationID: "acme"}}, plxerr.InvalidFormat},
		"an app's key":          {[]runtimes.Scope{{OrganizationID: f.Org, AppID: "demo"}}, plxerr.InvalidFormat},
		"no such organisation":  {[]runtimes.Scope{{OrganizationID: unknown}}, plxerr.ResourceNotFound},
		"no such app":           {[]runtimes.Scope{{OrganizationID: f.Org, AppID: unknown}}, plxerr.ResourceNotFound},
	} {
		_, err := f.svc.SetScopes(f.ctx, f.Owner, e.ID, c.scopes)
		wantCode(t, err, c.want, "the scopes "+name)
	}
	_, err = f.svc.Rotate(f.ctx, f.Owner, e.ID, h.request(t, runtimeproof.BackendVault, f.Now))
	wantCode(t, err, plxerr.ResourceExists, "a rotation to the keys in use")
	_, err = f.svc.Rotate(f.ctx, f.Owner, e.ID, "not a request")
	if err == nil {
		t.Error("a rotation took a malformed request")
	}
	_, err = f.svc.Enrol(f.ctx, f.Owner, runtimes.EnrolParams{Request: request(), Name: "nairobi", WorkloadIdentity: workload, Scopes: []runtimes.Scope{f.app()}})
	wantCode(t, err, plxerr.ResourceExists, "a second runtime of a name")
	if got, err := f.svc.Get(f.ctx, f.Owner, e.ID); err != nil || !reflect.DeepEqual(got, e) {
		t.Errorf("the runtime afterwards = %+v, %v", got, err)
	}

	if _, err := f.svc.Revoke(f.ctx, f.Owner, e.ID, "lost"); err != nil {
		t.Fatal(err)
	}
	for _, name := range []string{"scopes", "rotate", "revoke"} {
		wantCode(t, calls[name](e.ID), plxerr.RevisionConflict, name+" of a revoked runtime")
	}
}

// Verifies: USSD-031.
// A call that is cancelled, as when the database cannot be reached, fails and
// hands out nothing. It never reads as a missing runtime.
func TestCancelled_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	rt := f.authenticated(t, h, e.ID)
	ctx, cancel := context.WithCancel(f.ctx)
	cancel()
	for name, call := range map[string]func() (bool, error){
		"environments": func() (bool, error) { out, err := f.svc.Environments(ctx, rt); return len(out) > 0, err },
		"channel keys": func() (bool, error) { out, err := f.svc.ChannelKeys(ctx, rt, f.App); return len(out) > 0, err },
		"a connection": func() (bool, error) {
			out, err := f.svc.SealConnection(ctx, rt, runtimes.Connection{Kind: "ussd_adapter", ID: e.ID, OrganizationID: f.Org})
			return out.Ciphertext != nil, err
		},
		"a rotation of channel keys": func() (bool, error) { id, err := f.svc.RotateChannelKey(ctx, f.Owner, f.App); return id != "", err },
		"an organisation":            func() (bool, error) { id, err := f.svc.Organization(ctx, rt, f.App); return id != "", err },
		"a backend check": func() (bool, error) {
			return false, f.svc.CheckBackend(ctx, rt, f.Org, f.App, f.Envs["production"])
		},
		"get": func() (bool, error) { out, err := f.svc.Get(ctx, f.Owner, e.ID); return out.ID != "", err },
		"list": func() (bool, error) {
			out, err := f.svc.List(ctx, f.Owner, storage.Cursor{}, 10)
			return len(out) > 0, err
		},
		"revoke": func() (bool, error) { out, err := f.svc.Revoke(ctx, f.Owner, e.ID, "lost"); return out.ID != "", err },
	} {
		leaked, err := call()
		if !errors.Is(err, context.Canceled) || leaked {
			t.Errorf("%s: %v, something returned: %t", name, err, leaked)
		}
	}
	if got, err := f.svc.Get(f.ctx, f.Owner, e.ID); err != nil || got.Status != runtimes.StatusActive {
		t.Errorf("the runtime afterwards = %+v, %v", got, err)
	}
}
