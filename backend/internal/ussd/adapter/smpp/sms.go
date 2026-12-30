// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package smpp

import (
	"context"
	"crypto/sha256"
	"fmt"
	"slices"
	"strings"
	"unicode/utf16"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/gsm7"
)

// The room of one short message and of one segment of a long one, which loses
// six octets to the header that joins them.
const (
	smsGSM, segmentGSM   = 160, 153
	smsUCS2, segmentUCS2 = 70, 67
	maxSegments          = 255
	esmUDH               = 0x40
)

// split cuts septets or UTF-16 units into segments without parting an escape
// from its character or the halves of a surrogate pair.
func split[T byte | uint16](units []T, single, part int, pairStart func(T) bool) [][]T {
	if len(units) <= single {
		return [][]T{units}
	}
	var out [][]T
	for len(units) > part {
		n := part
		if pairStart(units[n-1]) {
			n--
		}
		out, units = append(out, units[:n]), units[n:]
	}
	return append(out, units)
}

// segments encodes a message into the user data of each short message.
func (a *Adapter) segments(text string, enc adapter.Encoding) (parts [][]byte, gsm bool, coding byte) {
	if enc == adapter.EncodingGSM7 {
		if septets, ok := gsm7.Encode(text); ok {
			return split(septets, smsGSM, segmentGSM, func(b byte) bool { return b == gsm7.Escape }), true, a.p.DCSGSM
		}
	}
	units := utf16.Encode([]rune(text))
	high := func(u uint16) bool { return u >= 0xD800 && u < 0xDC00 }
	for _, part := range split(units, smsUCS2, segmentUCS2, high) {
		parts = append(parts, ucs2Encode(string(utf16.Decode(part))))
	}
	return parts, false, a.p.DCSUCS2
}

// sender types a sender: a number, or a name.
func (*Adapter) sender(s string) Address {
	digits := strings.TrimPrefix(s, "+")
	if strings.Trim(digits, "0123456789") != "" {
		return Address{TON: 5, Addr: s}
	}
	if digits != s {
		return Address{TON: 1, NPI: 1, Addr: digits}
	}
	return Address{Addr: s}
}

// SendSMS sends a message, in segments when it is long, and returns the
// operator's ID of the last, the one a receipt is asked for.
func (a *Adapter) SendSMS(ctx context.Context, m adapter.SMS) (string, error) {
	if !a.p.Capabilities.Has(adapter.CapabilitySMS) {
		return "", adapter.Missing("SMS") //nolint:wrapcheck // a domain error
	}
	parts, gsm, coding := a.segments(m.Text, m.Encoding)
	if len(parts) > maxSegments {
		return "", plxerr.New(plxerr.InvalidFormat, "the message needs more than %d segments", maxSegments)
	}
	// A retry repeats the ID and so the reference that joins the segments.
	ref := sha256.Sum256([]byte(m.ID))
	id := ""
	for i, part := range parts {
		out := &PDU{
			ID: SubmitSM, Source: a.sender(m.Sender), Dest: a.destination(m.MSISDN), DataCoding: coding,
		}
		long, udh := len(parts) > 1, []byte(nil)
		if long && a.p.SAR {
			out.TLVs = []TLV{
				{Tag: TagSarMsgRefNum, Value: ref[:2]},
				{Tag: TagSarTotalSegments, Value: []byte{byte(len(parts))}}, //nolint:gosec // G115: at most 255 parts, checked above
				{Tag: TagSarSegmentSeqnum, Value: []byte{byte(i + 1)}},
			}
		} else if long {
			out.ESMClass = esmUDH
			udh = []byte{5, 0, 3, ref[0], byte(len(parts)), byte(i + 1)} //nolint:gosec // G115: at most 255 parts, checked above
		}
		if gsm && a.p.Packed {
			// The header takes 48 bits; one more aligns the septets.
			fill := 0
			if udh != nil {
				fill = 1
			}
			part = pack(part, fill)
		}
		out.ShortMessage = slices.Concat(udh, part)
		if i == len(parts)-1 {
			out.RegisteredDelivery = 1
		}
		var err error
		if id, err = a.submit(ctx, nil, out); err != nil {
			return "", plxerr.New(plxerr.GatewayUpstreamFailed, "the message was not accepted: %s", err)
		}
	}
	return id, nil
}

// networkError writes network_error_code: the network type and its code.
func networkError(v []byte) string {
	return fmt.Sprintf("%d-%d", v[0], int(v[1])<<8|int(v[2]))
}

// The message_state values of SMPP 3.4, 5.2.28.
var messageStates = map[byte]adapter.DeliveryState{
	1: adapter.DeliveryPending, 2: adapter.DeliveryDelivered, 3: adapter.DeliveryFailed,
	4: adapter.DeliveryFailed, 5: adapter.DeliveryFailed, 6: adapter.DeliveryPending,
	7: adapter.DeliveryPending, 8: adapter.DeliveryFailed,
}

// The words of a receipt in text form (SMPP 3.4, appendix B).
var textStates = map[string]adapter.DeliveryState{
	"ENROUTE": adapter.DeliveryPending, "ACCEPTD": adapter.DeliveryPending, "UNKNOWN": adapter.DeliveryPending,
	"DELIVRD": adapter.DeliveryDelivered, "EXPIRED": adapter.DeliveryFailed, "DELETED": adapter.DeliveryFailed,
	"UNDELIV": adapter.DeliveryFailed, "REJECTD": adapter.DeliveryFailed,
}

// receipt reads a delivery receipt from the parameters, else from the text.
// The text after "text:" quotes the message and is not read.
func receipt(p *PDU) (adapter.DeliveryReport, bool) {
	var r adapter.DeliveryReport
	id, hasID := p.TLV(TagReceiptedMessageID)
	if !hasID && p.ESMClass&0x3C != 0x04 {
		return r, false
	}
	r.ProviderID = strings.TrimRight(string(id), "\x00")
	if v, ok := p.TLV(TagMessageState); ok && len(v) == 1 {
		r.State = messageStates[v[0]]
	}
	if v, ok := p.TLV(TagNetworkErrorCode); ok && len(v) == 3 && (v[1] != 0 || v[2] != 0) {
		r.Reason = networkError(v)
	}
	head, _, _ := strings.Cut(string(p.ShortMessage), "text:")
	head, _, _ = strings.Cut(head, "Text:")
	for _, field := range strings.Fields(head) {
		key, value, _ := strings.Cut(field, ":")
		switch {
		case key == "id" && r.ProviderID == "":
			r.ProviderID = value
		case key == "stat" && r.State == 0:
			r.State = textStates[value]
		case key == "err" && r.Reason == "" && strings.Trim(value, "0") != "":
			r.Reason = value
		}
	}
	return r, r.ProviderID != "" && r.State != 0
}
