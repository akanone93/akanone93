// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package render

import (
	"strings"
	"unicode/utf8"
)

// The GSM 7-bit default alphabet of 3GPP TS 23.038 §6.2.1, in septet order.
// Position 0x1B is the escape to the extension table and stands for no
// character.
const gsmBasic = "@£$¥èéùìòÇ\nØø\rÅå" +
	"Δ_ΦΓΛΩΠΨΣΘΞ\x1bÆæßÉ" +
	" !\"#¤%&'()*+,-./" +
	"0123456789:;<=>?" +
	"¡ABCDEFGHIJKLMNO" +
	"PQRSTUVWXYZÄÖÑÜ§" +
	"¿abcdefghijklmno" +
	"pqrstuvwxyzäöñüà"

const gsmEscape = 0x1b

// gsmExtension returns the septet after the escape for a character of the
// extension table (§6.2.1.1).
func gsmExtension(r rune) (byte, bool) {
	switch r {
	case '\f':
		return 0x0a, true
	case '^':
		return 0x14, true
	case '{':
		return 0x28, true
	case '}':
		return 0x29, true
	case '\\':
		return 0x2f, true
	case '[':
		return 0x3c, true
	case '~':
		return 0x3d, true
	case ']':
		return 0x3e, true
	case '|':
		return 0x40, true
	case '€':
		return 0x65, true
	}
	return 0, false
}

func gsmSeptet(r rune) (byte, bool) {
	i := strings.IndexRune(gsmBasic, r)
	if i < 0 || r == gsmEscape {
		return 0, false
	}
	return byte(utf8.RuneCountInString(gsmBasic[:i])), true
}

func isBasic(r rune) bool { return r != gsmEscape && strings.ContainsRune(gsmBasic, r) }

// Units returns the number of septets s takes in GSM-7, two for a character
// of the extension table; ok is false when a character is in neither table.
func Units(s string) (n int, ok bool) {
	for _, r := range s {
		if isBasic(r) {
			n++
		} else if _, ext := gsmExtension(r); ext {
			n += 2
		} else {
			return 0, false
		}
	}
	return n, true
}

// Encode returns s as unpacked septets, one per byte; ok is false when s has
// a character GSM-7 lacks, because no text is transliterated (USSD-016).
func Encode(s string) (septets []byte, ok bool) {
	septets = make([]byte, 0, len(s))
	for _, r := range s {
		if b, basic := gsmSeptet(r); basic {
			septets = append(septets, b)
		} else if e, ext := gsmExtension(r); ext {
			septets = append(septets, gsmEscape, e)
		} else {
			return nil, false
		}
	}
	return septets, true
}

// Decode reads unpacked septets; ok is false for a byte above 127 or an
// escape that leads to no character of the extension table.
func Decode(septets []byte) (s string, ok bool) {
	table := []rune(gsmBasic)
	var out strings.Builder
	for i := 0; i < len(septets); i++ {
		b := septets[i]
		switch {
		case b >= 0x80:
			return "", false
		case b != gsmEscape:
			out.WriteRune(table[b])
		default:
			i++
			if i == len(septets) {
				return "", false
			}
			r, found := extensionRune(septets[i])
			if !found {
				return "", false
			}
			out.WriteRune(r)
		}
	}
	return out.String(), true
}

func extensionRune(b byte) (rune, bool) {
	for _, r := range "\f^{}\\[~]|€" {
		if e, _ := gsmExtension(r); e == b {
			return r, true
		}
	}
	return 0, false
}

// Pack packs septets into octets, least significant bits first (§6.1.2.1).
func Pack(septets []byte) []byte {
	out := make([]byte, (len(septets)*7+7)/8)
	for i, s := range septets {
		bit := i * 7
		v := uint16(s&0x7f) << (bit % 8)
		out[bit/8] |= byte(v)
		if v > 0xff {
			out[bit/8+1] |= byte(v >> 8)
		}
	}
	return out
}

// Unpack returns the first n septets of packed octets, or as many as the
// octets hold. The count cannot be told from the octets alone.
func Unpack(packed []byte, n int) []byte {
	n = max(0, min(n, len(packed)*8/7))
	out := make([]byte, n)
	for i := range out {
		bit := i * 7
		v := uint16(packed[bit/8])
		if bit/8+1 < len(packed) {
			v |= uint16(packed[bit/8+1]) << 8
		}
		out[i] = byte(v>>(bit%8)) & 0x7f
	}
	return out
}
