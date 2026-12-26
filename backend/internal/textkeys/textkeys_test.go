// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textkeys_test

import (
	"bytes"
	"encoding/hex"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/textkeys"
)

// Verifies: USSD-033, SEC-106.
// A key is fixed by the text-channel key and the purpose: what one side
// sealed, the other opens, and no purpose has the key of another. The value
// of one is pinned, because a changed derivation would open nothing that was
// sealed before it.
func TestDerive_USSD_033(t *testing.T) {
	t.Parallel()
	key := bytes.Repeat([]byte{7}, textkeys.Size)
	seen := map[string]textkeys.Purpose{hex.EncodeToString(key): "the text-channel key itself"}
	for _, p := range []textkeys.Purpose{textkeys.Session, textkeys.NumberHash, textkeys.UserData, textkeys.Messages} {
		a, err := textkeys.Derive(key, p)
		if err != nil || len(a) != textkeys.Size {
			t.Fatalf("%s: %d bytes, %v", p, len(a), err)
		}
		if other, ok := seen[hex.EncodeToString(a)]; ok {
			t.Errorf("%s and %s have one key", p, other)
		}
		seen[hex.EncodeToString(a)] = p
	}
	const want = "8449b1bcf17e51b14e9313a25fdf7a0795d398fdc673795f40d8c112c72c1ea5"
	if a, _ := textkeys.Derive(key, textkeys.Session); hex.EncodeToString(a) != want {
		t.Errorf("the session key is %x", a)
	}
	for _, size := range []int{0, 16, 31, 33} {
		if _, err := textkeys.Derive(make([]byte, size), textkeys.Session); err == nil {
			t.Errorf("a text-channel key of %d bytes is taken", size)
		}
	}
}
