// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package keyring_test

import (
	"bytes"
	"context"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textkeys"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/userdata/keyring"
)

// world builds a world whose app has two text-channel keys, and returns them
// as the server runtimes open them, the first one first.
func world(t *testing.T) (*governancetest.World, []string, [][]byte) {
	t.Helper()
	w := governancetest.New(t)
	configs, err := seccfg.New(seccfg.Options{DB: w.DB, Audit: w.Log, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	svc, err := runtimes.New(runtimes.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Limits: limits.Defaults(), Crypter: w.Signer, Settings: configs, Now: w.Clock,
	})
	if err != nil {
		t.Fatal(err)
	}
	for range 2 {
		if _, err := svc.RotateChannelKey(t.Context(), w.Owner, w.App); err != nil {
			t.Fatal(err)
		}
		w.Now = w.Now.Add(time.Second)
	}
	var ids []string
	var keys [][]byte
	if err := w.DB.InTx(t.Context(), storage.Tenant{OrganizationID: w.Org}, func(ctx context.Context, tx pgx.Tx) error {
		return runtimes.OpenChannelKeys(ctx, dbgen.New(tx), w.Signer, w.App, func(id string, key []byte) error {
			ids, keys = append(ids, id), append(keys, bytes.Clone(key))
			return nil
		})
	}); err != nil {
		t.Fatal(err)
	}
	return w, ids, keys
}

func derive(t *testing.T, key []byte, p textkeys.Purpose) []byte {
	t.Helper()
	out, err := textkeys.Derive(key, p)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// Verifies: SEC-162, SRV-022.
// The api role derives the data keys of an app, the first one first, in a
// transaction of its organisation only.
func TestKeys_SEC_162(t *testing.T) {
	t.Parallel()
	w, ids, channel := world(t)
	of := func(organization, app string) (out []userdata.Key, err error) {
		err = w.DB.InTx(t.Context(), storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
			out, err = keyring.Keys(ctx, dbgen.New(tx), w.Signer, app)
			return err
		})
		return out, err
	}
	got, err := of(w.Org, w.App)
	if err != nil || len(got) != 2 {
		t.Fatalf("%d keys, %v", len(got), err)
	}
	for i, k := range got {
		if k.ID != ids[i] || !bytes.Equal(k.Secret, derive(t, channel[i], textkeys.UserData)) {
			t.Errorf("key %d is not derived from the app's key %d", i, i)
		}
	}
	if none, err := of(w.Org, w.NewID(t)); err != nil || len(none) != 0 {
		t.Errorf("an app without keys: %d keys, %v", len(none), err)
	}
	if theirs, err := of(w.NewID(t), w.App); err != nil || len(theirs) != 0 {
		t.Errorf("another organisation reads %d keys, %v", len(theirs), err)
	}
	if _, err := of(w.Org, "demo"); err == nil {
		t.Error("an app named by its key was accepted")
	}
}
