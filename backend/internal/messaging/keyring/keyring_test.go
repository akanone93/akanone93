// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package keyring_test

import (
	"bytes"
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/messaging/keyring"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textkeys"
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

// Verifies: USSD-038, SRV-022.
// Messages are sealed under the newest key and open by its identifier; a
// number's pseudonym is made with the first key. An app without a key, another
// organisation and an unknown identifier get none.
func TestKeys_USSD_038(t *testing.T) {
	t.Parallel()
	w, ids, channel := world(t)
	k := keyring.Keys{DB: w.DB, Crypter: w.Signer}
	ctx := t.Context()

	key, id, err := k.MessageKey(ctx, w.Org, w.App)
	if err != nil || id != ids[1] || !bytes.Equal(key, derive(t, channel[1], textkeys.Messages)) {
		t.Fatalf("the current message key is of %s, %v", id, err)
	}
	for i := range ids {
		got, err := k.OpenMessageKey(ctx, w.Org, w.App, ids[i])
		if err != nil || !bytes.Equal(got, derive(t, channel[i], textkeys.Messages)) {
			t.Errorf("the message key %d: %v", i, err)
		}
	}
	const number = "+251911234567"
	m := hmac.New(sha256.New, derive(t, channel[0], textkeys.NumberHash))
	_, _ = m.Write([]byte(number))
	if got, err := k.NumberHash(ctx, w.Org, w.App, number); err != nil || got != hex.EncodeToString(m.Sum(nil)) {
		t.Errorf("the pseudonym = %q, %v", got, err)
	}

	if got, err := k.OpenMessageKey(ctx, w.Org, w.App, w.NewID(t)); err == nil || got != nil {
		t.Errorf("an unknown identifier: %v", err)
	}
	for name, at := range map[string][2]string{"an app without keys": {w.Org, w.NewID(t)}, "another organisation": {w.NewID(t), w.App}} {
		got, _, err := k.MessageKey(ctx, at[0], at[1])
		if code, _ := plxerr.CodeOf(err); code != plxerr.PreconditionFailed || got != nil {
			t.Errorf("%s, the message key: %v", name, err)
		}
		hash, err := k.NumberHash(ctx, at[0], at[1], number)
		if code, _ := plxerr.CodeOf(err); code != plxerr.PreconditionFailed || hash != "" {
			t.Errorf("%s, the pseudonym: %v", name, err)
		}
	}
	cancelled, cancel := context.WithCancel(ctx)
	cancel()
	if got, _, err := k.MessageKey(cancelled, w.Org, w.App); err == nil || got != nil {
		t.Error("a cancelled call returned a key")
	}
}
