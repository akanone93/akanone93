// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"strings"
	"testing"
)

// Verifies: CLI-014.
// A message is GSM-7 where every character has a place in it, else UCS-2,
// and a pair of units is not split between two parts.
func TestSMSSegments_CLI_014(t *testing.T) {
	t.Parallel()
	a := func(n int) string { return strings.Repeat("a", n) }
	for _, c := range []struct {
		name, text, encoding string
		segments             int
	}{
		{"empty", "", SMSEncodingGSM7, 1},
		{"one", a(160), SMSEncodingGSM7, 1},
		{"two", a(161), SMSEncodingGSM7, 2},
		{"full two", a(306), SMSEncodingGSM7, 2},
		{"escape pair kept", a(152) + "€" + a(152), SMSEncodingGSM7, 3},
		{"ucs2 one", strings.Repeat("ሀ", 70), SMSEncodingUCS2, 1},
		{"ucs2 two", strings.Repeat("ሀ", 71), SMSEncodingUCS2, 2},
		{"surrogate kept", strings.Repeat("ሀ", 66) + "😀" + strings.Repeat("ሀ", 66), SMSEncodingUCS2, 3},
	} {
		if n, enc := smsSegments(c.text); n != c.segments || enc != c.encoding {
			t.Errorf("%s: %d %s", c.name, n, enc)
		}
	}
}
