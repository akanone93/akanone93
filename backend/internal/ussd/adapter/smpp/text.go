// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpp

import (
	"strings"
	"unicode/utf16"
)

// The default alphabet of GSM 03.38 by septet, and its extension table. The
// escape septet 0x1B has a placeholder that is never matched.
const (
	gsmBasic = "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞ\x1bÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?" +
		"¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà"
	gsmEscape = 0x1B
)

var gsmExtension = [...]struct {
	code byte
	r    rune
}{
	{0x0A, '\f'},
	{0x14, '^'},
	{0x28, '{'},
	{0x29, '}'},
	{0x2F, '\\'},
	{0x3C, '['},
	{0x3D, '~'},
	{0x3E, ']'},
	{0x40, '|'},
	{0x65, '€'},
}

// gsm7Encode returns one septet per byte, or false when the text needs UCS-2.
func gsm7Encode(s string) ([]byte, bool) {
	out := make([]byte, 0, len(s))
next:
	for _, r := range s {
		i := 0
		for _, c := range gsmBasic {
			if c == r && i != gsmEscape {
				out = append(out, byte(i))
				continue next
			}
			i++
		}
		for _, e := range gsmExtension {
			if e.r == r {
				out = append(out, gsmEscape, e.code)
				continue next
			}
		}
		return nil, false
	}
	return out, true
}

func gsm7Decode(septets []byte) string {
	table := []rune(gsmBasic)
	var b strings.Builder
	escaped := false
	for _, v := range septets {
		v &= 0x7F
		if escaped {
			escaped = false
			r := table[v]
			for _, e := range gsmExtension {
				if e.code == v {
					r = e.r
				}
			}
			b.WriteRune(r)
		} else if v == gsmEscape {
			escaped = true
		} else {
			b.WriteRune(table[v])
		}
	}
	return b.String()
}

// pack puts septets into octets after fill zero bits, which align a message
// behind a user data header. Seven spare bits are padded with a carriage
// return, as USSD does, so that they are not read as "@".
func pack(septets []byte, fill int) []byte {
	if (fill+7*len(septets))%8 == 1 {
		septets = append(septets[:len(septets):len(septets)], '\r')
	}
	out := make([]byte, (fill+7*len(septets)+7)/8)
	bit := fill
	for _, s := range septets {
		v := uint16(s&0x7F) << (bit % 8)
		out[bit/8] |= byte(v)
		if v > 0xFF {
			out[bit/8+1] |= byte(v >> 8)
		}
		bit += 7
	}
	return out
}

func unpack(b []byte) []byte {
	out := make([]byte, len(b)*8/7)
	for i := range out {
		bit := 7 * i
		v := uint16(b[bit/8]) >> (bit % 8)
		if bit%8 > 1 {
			v |= uint16(b[bit/8+1]) << (8 - bit%8)
		}
		out[i] = byte(v & 0x7F)
	}
	// The padding of a full last octet is not part of the text.
	if n := len(out); n > 0 && n%8 == 0 && (out[n-1] == '\r' || out[n-1] == 0) {
		out = out[:n-1]
	}
	return out
}

func ucs2Encode(s string) []byte {
	units := utf16.Encode([]rune(s))
	out := make([]byte, 0, 2*len(units))
	for _, u := range units {
		out = append(out, byte(u>>8), byte(u))
	}
	return out
}

func ucs2Decode(b []byte) string {
	units := make([]uint16, len(b)/2)
	for i := range units {
		units[i] = uint16(b[2*i])<<8 | uint16(b[2*i+1])
	}
	return string(utf16.Decode(units))
}
