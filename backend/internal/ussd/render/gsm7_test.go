// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package render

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
		if back, ok := Decode(septets); !ok || (tt.ok && back != tt.text) {
			t.Errorf("Decode(%x) = %q, %v", septets, back, ok)
		}
	}
	if len([]rune(gsmBasic)) != 128 {
		t.Errorf("the alphabet has %d positions", len([]rune(gsmBasic)))
	}
	for _, bad := range [][]byte{{0x80}, {27}, {27, 0x00}} {
		if _, ok := Decode(bad); ok {
			t.Errorf("Decode(%x) succeeded", bad)
		}
	}
	// 3GPP TS 23.038: "hello" packed.
	hello, _ := Encode("hello")
	packed := []byte{0xe8, 0x32, 0x9b, 0xfd, 0x06}
	if got := Pack(hello); !bytes.Equal(got, packed) {
		t.Errorf("Pack = %x", got)
	}
	if got := Unpack(packed, 5); !bytes.Equal(got, hello) {
		t.Errorf("Unpack = %x", got)
	}
	if len(Unpack(packed, 99)) != 5 || len(Unpack(packed, -1)) != 0 {
		t.Error("Unpack does not keep to the octets")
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
		back, ok := Decode(Unpack(Pack(septets), len(septets)))
		if !ok || back != s {
			t.Fatalf("round trip of %q gives %q, %v", s, back, ok)
		}
	})
}
