// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package keyuse_test

import (
	"context"
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/keyuse"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage/storagetest"
)

type tokens struct{ signing.TokenSigner }

func (tokens) SignToken(context.Context, signing.TokenClass, []byte) ([]byte, string, error) {
	return nil, "token-key", nil
}

// Verifies: SEC-145.
// Signatures of every kind appear in a signed record, records follow each
// other without a gap, and a minute without any has one too.
func TestKeyUseRecords_SEC_145(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	db := storagetest.Open(t)
	file, err := signing.NewFile(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	c := keyuse.NewCounter()
	s := c.Signer(file, func(ref string) string { return "kind of " + ref })
	for range 3 {
		if _, _, err := s.Sign(ctx, "targets", []byte("x")); err != nil {
			t.Fatal(err)
		}
	}
	head := base64.RawURLEncoding.EncodeToString([]byte(`{"typ":"plux-assertion+jwt"}`))
	if _, _, err := c.TokenSigner(tokens{}).SignToken(ctx, "", []byte(head+".e30")); err != nil {
		t.Fatal(err)
	}
	if err := c.Flush(ctx, db); err != nil {
		t.Fatal(err)
	}
	p := &keyuse.Publisher{DB: db, Signer: file, Key: "audit"}
	at := time.Now().Add(time.Minute)
	for _, now := range []time.Time{at, at, at.Add(3 * time.Minute)} {
		if err := p.Publish(ctx, now); err != nil {
			t.Fatal(err)
		}
	}
	records, err := p.List(ctx, 0)
	if err != nil || len(records) != 2 {
		t.Fatalf("%d records, %v; one span signed twice is one record", len(records), err)
	}
	public, _, err := file.PublicKey(ctx, "audit")
	if err != nil {
		t.Fatal(err)
	}
	type doc struct {
		Previous, From, Until string
		Keys                  []struct{ Kind, Uses string }
	}
	docs := make([]doc, 2)
	for i, r := range records {
		if !ed25519.Verify(public, r.Signed, r.Signature) {
			t.Errorf("record %d is not signed", i+1)
		}
		if err := json.Unmarshal(r.Signed, &docs[i]); err != nil {
			t.Fatal(err)
		}
	}
	uses := map[string]string{}
	for _, k := range docs[0].Keys {
		uses[k.Kind] = k.Uses
	}
	if uses["kind of targets"] != "3" || uses["plux-assertion+jwt"] != "1" {
		t.Errorf("uses %v", uses)
	}
	sum := sha256.Sum256(records[0].Signed)
	if docs[1].Previous != hex.EncodeToString(sum[:]) || docs[1].From != docs[0].Until || len(docs[1].Keys) != 0 {
		t.Errorf("the second record does not follow the first: %+v after %+v", docs[1], docs[0])
	}
}
