// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package gsm7 is the GSM 7-bit default alphabet and its extension table, as
// 3GPP TS 23.038 defines them. The renderer counts with it and the adapters
// encode with it, so that both agree on what fits a message (USSD-016).
package gsm7

import (
	"strings"
	"unicode/utf8"
)

// The GSM 7-bit default alphabet of 3GPP TS 23.038 §6.2.1, in septet order.
// Position 0x1B is the escape to the extension table and stands for no
// character.
const basic = "@£$¥èéùìòÇ\nØø\rÅå" +
	"Δ_ΦΓΛΩΠΨΣΘΞ\x1bÆæßÉ" +
	" !\"#¤%&'()*+,-./" +
	"0123456789:;<=>?" +
	"¡ABCDEFGHIJKLMNO" +
	"PQRSTUVWXYZÄÖÑÜ§" +
	"¿abcdefghijklmno" +
	"pqrstuvwxyzäöñüà"

// Escape is the septet that leads to the extension table. It and the septet
// behind it belong together.
const Escape = 0x1b

// extension returns the septet after the escape for a character of the
// extension table (§6.2.1.1).
func extension(r rune) (byte, bool) {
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

func septet(r rune) (byte, bool) {
	i := strings.IndexRune(basic, r)
	if i < 0 || r == Escape {
		return 0, false
	}
	return byte(utf8.RuneCountInString(basic[:i])), true //nolint:gosec // G115: the alphabet has 128 letters
}

func isBasic(r rune) bool { return r != Escape && strings.ContainsRune(basic, r) }

// Units returns the number of septets s takes in GSM-7, two for a character
// of the extension table; ok is false when a character is in neither table.
func Units(s string) (n int, ok bool) {
	for _, r := range s {
		if isBasic(r) {
			n++
		} else if _, found := extension(r); found {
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
		if b, found := septet(r); found {
			septets = append(septets, b)
		} else if e, found := extension(r); found {
			septets = append(septets, Escape, e)
		} else {
			return nil, false
		}
	}
	return septets, true
}

// Decode reads unpacked septets, ignoring the high bit of each byte. A code
// the extension table does not have is read from the basic one, as §6.2.1.1
// asks of a receiver, and an escape at the end stands for nothing.
func Decode(septets []byte) string {
	table := []rune(basic)
	var out strings.Builder
	escaped := false
	for _, b := range septets {
		b &= 0x7f
		if b == Escape && !escaped {
			escaped = true
			continue
		}
		r := table[b]
		if escaped {
			if e, found := extensionRune(b); found {
				r = e
			}
			escaped = false
		}
		if r != Escape {
			out.WriteRune(r)
		}
	}
	return out.String()
}

func extensionRune(b byte) (rune, bool) {
	for _, r := range "\f^{}\\[~]|€" {
		if e, _ := extension(r); e == b {
			return r, true
		}
	}
	return 0, false
}
