// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata

import (
	"bytes"
	"testing"

	"github.com/jackc/pgx/v5/pgtype"
)

// Verifies: SEC-106, CHN-016.
// A sealed record opens at its place and for its person, and nowhere else.
func TestPerson_RecordOpensOnlyAtItsPlace_SEC_106(t *testing.T) {
	t.Parallel()
	key := func(id string, b byte) Key { return Key{ID: id, Secret: bytes.Repeat([]byte{b}, keySize)} }
	const first, second = "01930000-0000-7000-8000-000000000001", "01930000-0000-7000-8000-000000000002"
	app, other := pgtype.UUID{Bytes: [16]byte{1}, Valid: true}, pgtype.UUID{Bytes: [16]byte{2}, Valid: true}
	made := func(k Key, app pgtype.UUID, user string) *person {
		p, err := newPerson(k, app, user)
		if err != nil {
			t.Fatal(err)
		}
		return p
	}
	p := made(key(first, 1), app, "anna")
	at := place{environment: app, collection: "wallet/notes", keyHash: p.keyHash("wallet/notes", "k"), version: 3}
	sealed := p.sealRecord(at, "k", []byte(`{"n":1}`))
	if k, v, err := made(key(first, 1), app, "anna").openRecord(at, sealed); err != nil || k != "k" || string(v) != `{"n":1}` {
		t.Fatalf("the record opens as %q, %q, %v", k, v, err)
	}
	change := func(f func(*place)) place { c := at; f(&c); return c }
	for name, tc := range map[string]struct {
		p  *person
		at place
	}{
		"another person":      {made(key(first, 1), app, "ben"), at},
		"another app":         {made(key(first, 1), other, "anna"), at},
		"another data key":    {made(key(second, 2), app, "anna"), at},
		"another environment": {p, change(func(c *place) { c.environment = other })},
		"another collection":  {p, change(func(c *place) { c.collection = "airtime/notes" })},
		"another key":         {p, change(func(c *place) { c.keyHash = p.keyHash("wallet/notes", "l") })},
		"another version":     {p, change(func(c *place) { c.version = 2 })},
	} {
		if _, _, err := tc.p.openRecord(tc.at, sealed); err == nil {
			t.Errorf("the record opens for %s", name)
		}
	}
	if bytes.Equal(p.keyHash("a", "bc"), p.keyHash("ab", "c")) || bytes.Equal(p.keyHash("a", "k"), made(key(first, 1), app, "ben").keyHash("a", "k")) {
		t.Error("two records have one hash")
	}
	for name, k := range map[string]Key{"a short key": {ID: first, Secret: []byte("short")}, "a key without an ID": {Secret: bytes.Repeat([]byte{1}, keySize)}} {
		if _, err := newPerson(k, app, "anna"); err == nil {
			t.Errorf("%s is accepted", name)
		}
	}
}

// Verifies: CHN-031.
// The lock of a person depends on the app and the person and on no key, and
// is one of a bounded number.
func TestLockOf_CHN_031(t *testing.T) {
	t.Parallel()
	app, other := pgtype.UUID{Bytes: [16]byte{1}, Valid: true}, pgtype.UUID{Bytes: [16]byte{2}, Valid: true}
	if lockOf(app, "anna") == lockOf(other, "anna") || lockOf(app, "anna") == lockOf(app, "ben") {
		t.Error("the lock does not depend on the app and the person")
	}
	if a, b := uint64(lockOf(app, "anna")), uint64(lockOf(app, "ben")); a/lockBuckets != b/lockBuckets { //nolint:gosec // the same bits
		t.Error("the people of an app do not share its locks")
	}
}
