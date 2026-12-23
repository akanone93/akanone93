// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package gsm7

import (
	"bytes"
	"testing"
	"unicode/utf8"
)

// Verifies: USSD-016.
func TestGSM7_USSD_016(t *testing.T) {
	t.Parallel()
	tests := []struct {
		text    string
		septets []byte
		ok      bool
	}{
		{"", []byte{}, true},
		{"@£\n", []byte{0x00, 0x01, 0x0a}, true},
		{"Aa0 à", []byte{0x41, 0x61, 0x30, 0x20, 0x7f}, true},
		{"€[]{}^~|\\\f", []byte{27, 0x65, 27, 0x3c, 27, 0x3e, 27, 0x28, 27, 0x29, 27, 0x14, 27, 0x3d, 27, 0x40, 27, 0x2f, 27, 0x0a}, true},
		{"ç", nil, false},
		{"\x1b", nil, false},
		{"ሀ", nil, false},
	}
	for _, tt := range tests {
		septets, ok := Encode(tt.text)
		n, counted := Units(tt.text)
		if ok != tt.ok || counted != tt.ok || n != len(tt.septets) || !bytes.Equal(septets, tt.septets) {
			t.Errorf("Encode(%q) = %x, %v; Units %d, %v", tt.text, septets, ok, n, counted)
		}
		if back := Decode(septets); tt.ok && back != tt.text {
			t.Errorf("Decode(%x) = %q", septets, back)
		}
	}
	if len([]rune(basic)) != 128 {
		t.Errorf("the alphabet has %d positions", len([]rune(basic)))
	}
	// What a receiver does with codes no table has (3GPP TS 23.038 §6.2.1.1).
	for sent, want := range map[string]string{"\x1b": "", "\x1b\x1b": "", "\x1b\x41": "A", "\xc1": "A", "a\x1b": "a"} {
		if got := Decode([]byte(sent)); got != want {
			t.Errorf("Decode(%x) = %q, want %q", sent, got, want)
		}
	}
}

// Verifies: USSD-016.
func FuzzGSM7RoundTrip_USSD_016(f *testing.F) {
	for _, s := range []string{"", "hello", "€{}[]", "@@@@@@@@", "1234567\r", "ሀ"} {
		f.Add(s)
	}
	f.Fuzz(func(t *testing.T, s string) {
		septets, ok := Encode(s)
		if !ok || !utf8.ValidString(s) {
			return
		}
		if back := Decode(septets); back != s {
			t.Fatalf("round trip of %q gives %q", s, back)
		}
	})
}
