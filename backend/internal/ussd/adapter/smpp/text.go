// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpp

import "unicode/utf16"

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
		out[bit/8] |= byte(v) //nolint:gosec // G115: the low octet is meant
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
		out = append(out, byte(u>>8), byte(u)) //nolint:gosec // G115: the two octets of a unit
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
