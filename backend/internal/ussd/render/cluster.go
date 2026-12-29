// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package render

import (
	"unicode"
	"unicode/utf16"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/ussd/gsm7"
)

// The names of the encodings in the channel's registry entry.
const (
	encodingGSM = "gsm7"
	encodingUCS = "ucs2"
)

// measure chooses the encoding of a text and counts it in that encoding's
// own units: GSM-7 when every character is in it, else UTF-16 code units
// (USSD-016).
func measure(s string) (encoding string, units int) {
	if n, ok := gsm7.Units(s); ok {
		return encodingGSM, n
	}
	for _, r := range s {
		units += max(1, utf16.RuneLen(r))
	}
	return encodingUCS, units
}

const zeroWidthJoiner = '\u200d'

// extends reports whether r belongs to the character before it: a combining
// mark, a joiner, a variation selector, an emoji skin tone or a tag.
func extends(r rune) bool {
	if r < 0x300 {
		return false // no mark or joiner comes before the combining marks
	}
	return unicode.In(r, unicode.M, unicode.Variation_Selector) ||
		r == zeroWidthJoiner || r == '\u200c' ||
		(r >= 0x1f3fb && r <= 0x1f3ff) || (r >= 0xe0020 && r <= 0xe007f)
}

func regionalIndicator(r rune) bool { return r >= 0x1f1e6 && r <= 0x1f1ff }

// boundaries returns the byte offsets inside s at which it may be cut without
// breaking a grapheme-like cluster.
func boundaries(s string) []int {
	var out []int
	var previous rune
	flags := 0 // regional indicators in a row before the offset
	for i, r := range s {
		pair := regionalIndicator(r) && flags%2 == 1
		if i > 0 && !extends(r) && previous != zeroWidthJoiner && !pair {
			out = append(out, i)
		}
		if regionalIndicator(r) {
			flags++
		} else {
			flags = 0
		}
		previous = r
	}
	return out
}

// runeBoundaries is the last resort for a cluster longer than a whole part:
// it still never splits a code point, so never a surrogate pair.
func runeBoundaries(s string) []int {
	var out []int
	for i := range s {
		if i > 0 && utf8.RuneStart(s[i]) {
			out = append(out, i)
		}
	}
	return out
}

// Measure returns the encoding a text travels in and how many of that
// encoding's units it takes, for a budget meter (USSD-016).
func Measure(s string) (encoding string, units int) { return measure(s) }
