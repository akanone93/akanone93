// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging

import (
	"unicode/utf16"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/gsm7"
)

// The sizes of a short message (3GPP TS 23.040), in septets of GSM-7 and in
// UTF-16 units of UCS-2: alone, and as a part of a longer one, whose header
// takes some of it.
const (
	singleGSM, partGSM   = 160, 153
	singleUCS2, partUCS2 = 70, 67
)

// segments returns how many short messages a text takes and how it is
// encoded: GSM-7 where every character has a place in it, else UCS-2.
func segments(text string) (int, adapter.Encoding) {
	if units, ok := gsm7.Encode(text); ok {
		return parts(units, singleGSM, partGSM, func(b byte) bool { return b == gsm7.Escape }), adapter.EncodingGSM7
	}
	high := func(u uint16) bool { return u >= 0xD800 && u < 0xDC00 }
	return parts(utf16.Encode([]rune(text)), singleUCS2, partUCS2, high), adapter.EncodingUCS2
}

// parts counts as the adapters split: a pair of units stays together.
func parts[T byte | uint16](units []T, single, part int, pairStart func(T) bool) int {
	if len(units) <= single {
		return 1
	}
	n := 1
	for ; len(units) > part; n++ {
		size := part
		if pairStart(units[size-1]) {
			size--
		}
		units = units[size:]
	}
	return n
}
